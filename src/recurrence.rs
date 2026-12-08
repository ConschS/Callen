//! Date-based iCalendar recurrence. Times are floating wall-clock values, never converted.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use chrono::{Datelike, NaiveDate, TimeZone};
use rrule::{Frequency, RRule, RRuleSet, Unvalidated};

use crate::model::{Event, EventOverride, Time};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// The original date in the series; this is the identity used by skips.
    pub source_date: NaiveDate,
    pub date: NaiveDate,
    pub start: Time,
    pub end: Time,
}

pub struct Schedule {
    set: RRuleSet,
    skips: BTreeSet<NaiveDate>,
}

impl Schedule {
    pub fn new(event: &Event) -> Result<Self> {
        let text = event_rule(event)?.context("No recurrence rule")?;
        let mut keys = BTreeSet::new();
        for part in text.split(';') {
            let (key, value) = part
                .split_once('=')
                .context("Use a repeat pattern such as weekly, or a valid RRULE")?;
            ensure!(keys.insert(key), "Duplicate RRULE field: {key}");
            if matches!(key, "COUNT" | "INTERVAL") {
                ensure!(
                    value.parse::<u32>().is_ok_and(|number| number > 0),
                    "{key} must be a positive whole number"
                );
            }
        }
        ensure!(
            !(keys.contains("COUNT") && keys.contains("UNTIL")),
            "Use COUNT or UNTIL, not both"
        );
        let rule: RRule<Unvalidated> = text.parse().context("Invalid recurrence rule")?;
        ensure!(
            matches!(
                rule.get_freq(),
                Frequency::Daily | Frequency::Weekly | Frequency::Monthly | Frequency::Yearly
            ),
            "Use a daily, weekly, monthly, or yearly recurrence"
        );
        ensure!(
            rule.get_by_hour().is_empty()
                && rule.get_by_minute().is_empty()
                && rule.get_by_second().is_empty(),
            "Series use the start field for their time; omit BYHOUR, BYMINUTE, and BYSECOND"
        );
        ensure!(
            (1..=9999).contains(&event.date.year()),
            "Recurring dates must be in years 0001–9999"
        );
        // RRULE needs a datetime. A fixed, neutral clock is used only for date
        // arithmetic: no system offset or daylight-saving rules affect events.
        let start = rrule::Tz::UTC
            .with_ymd_and_hms(
                event.date.year(),
                event.date.month(),
                event.date.day(),
                u32::from(event.start.0 / 60),
                u32::from(event.start.0 % 60),
                0,
            )
            .single()
            .context("Invalid start time")?;
        let set =
            RRuleSet::new(start).rrule(rule.validate(start).context("Invalid recurrence rule")?);
        let schedule = Self {
            set,
            skips: event.skips.iter().copied().collect(),
        };
        let first = schedule.set.clone().all(1);
        ensure!(
            !first.limited || !first.dates.is_empty(),
            "Recurrence pattern cannot produce an occurrence"
        );
        ensure!(
            first
                .dates
                .first()
                .is_some_and(|date| date.date_naive() == event.date),
            "The first date must match the repeat pattern and precede its end"
        );
        if let Some(last) = event.overrides.keys().next_back() {
            let mut remaining: BTreeSet<_> = event.overrides.keys().copied().collect();
            for (source_date, span) in &event.overrides {
                span.validate()?;
                ensure!(
                    (1..=9999).contains(&source_date.year())
                        && (1..=9999).contains(&span.date.year()),
                    "Occurrence exception dates must be in years 0001–9999"
                );
                ensure!(
                    !schedule.skips.contains(source_date),
                    "An occurrence cannot be both skipped and overridden"
                );
            }
            schedule.visit(Some(*last), |date| {
                remaining.remove(&date);
                !remaining.is_empty()
            });
            ensure!(
                remaining.is_empty(),
                "An override must refer to an existing occurrence of this series"
            );
        }
        Ok(schedule)
    }

    /// COUNT applies before skips (EXDATE semantics).
    fn visit(&self, through: Option<NaiveDate>, mut visitor: impl FnMut(NaiveDate) -> bool) {
        for generated in &self.set.clone().limit() {
            let date = generated.date_naive();
            if through.is_some_and(|through| date > through) {
                break;
            }
            if !self.skips.contains(&date) && !visitor(date) {
                break;
            }
        }
    }

    pub fn has_occurrences(&self) -> bool {
        let mut exists = false;
        self.visit(None, |_| {
            exists = true;
            false
        });
        exists
    }

    pub fn allocation(&self, event: &Event) -> u32 {
        let bounded = self
            .set
            .get_rrule()
            .iter()
            .any(|rule| rule.get_count().is_some() || rule.get_until().is_some());
        if !bounded {
            return if self.has_occurrences() { u32::MAX } else { 0 };
        }
        let mut total = 0u32;
        self.visit(None, |date| {
            total = total.saturating_add(event.span(date).duration());
            total < u32::MAX
        });
        total
    }

    pub fn occurrences(&self, event: &Event, from: NaiveDate, to: NaiveDate) -> Vec<Occurrence> {
        let mut result = Vec::new();
        self.visit(Some(to), |source_date| {
            if !event.overrides.contains_key(&source_date) && source_date >= from {
                result.push(occurrence(event, source_date));
            }
            true
        });
        // Exceptions can move either direction, far outside their original week.
        for source_date in event.overrides.keys() {
            let occurrence = occurrence(event, *source_date);
            if (from..=to).contains(&occurrence.date) {
                result.push(occurrence);
            }
        }
        result.sort_by_key(|occ| (occ.date, occ.start, occ.source_date));
        result
    }

    pub fn nearest(
        &self,
        event: &Event,
        target: (NaiveDate, Time, Option<NaiveDate>),
        reverse: bool,
        inclusive: bool,
    ) -> Option<Occurrence> {
        let matches = |occ: &Occurrence| {
            let order = if let Some(source_date) = target.2 {
                (occ.date, occ.start, occ.source_date).cmp(&(target.0, target.1, source_date))
            } else {
                (occ.date, occ.start).cmp(&(target.0, target.1))
            };
            (if reverse {
                order.is_lt()
            } else {
                order.is_gt()
            }) || (inclusive && order.is_eq())
        };
        let mut result = None;
        self.visit(None, |source_date| {
            if event.overrides.contains_key(&source_date) {
                return true;
            }
            let occ = occurrence(event, source_date);
            if matches(&occ) {
                result = Some(occ);
                if !reverse {
                    return false;
                }
            } else if reverse && (occ.date, occ.start) >= (target.0, target.1) {
                return false;
            }
            true
        });
        for source_date in event.overrides.keys() {
            let occ = occurrence(event, *source_date);
            if matches(&occ) {
                let key = (occ.date, occ.start, occ.source_date);
                if result.as_ref().is_none_or(|current: &Occurrence| {
                    let current = (current.date, current.start, current.source_date);
                    if reverse {
                        key > current
                    } else {
                        key < current
                    }
                }) {
                    result = Some(occ);
                }
            }
        }
        result
    }
}

fn occurrence(event: &Event, source_date: NaiveDate) -> Occurrence {
    let span = event.span(source_date);
    Occurrence {
        source_date,
        date: span.date,
        start: span.start,
        end: span.end,
    }
}

pub fn occurrences(event: &Event, from: NaiveDate, to: NaiveDate) -> Result<Vec<Occurrence>> {
    if event.is_recurring() {
        return Ok(Schedule::new(event)?.occurrences(event, from, to));
    }
    Ok(if (from..=to).contains(&event.date) {
        vec![occurrence(event, event.date)]
    } else {
        Vec::new()
    })
}

/// Move only the selected occurrence. The root schedule always stays intact.
pub fn move_event(
    event: &Event,
    source_date: NaiveDate,
    date: NaiveDate,
    start: Time,
) -> Result<Event> {
    let previous = event.span(source_date);
    let end = Time(
        start
            .0
            .checked_add(previous.duration() as u16)
            .filter(|end| *end <= 1440)
            .context("The moved event must end within its day")?,
    );
    let mut moved = event.clone();
    moved.set_span(source_date, EventOverride { date, start, end })?;
    Ok(moved)
}

pub(crate) fn is_once(input: &str) -> bool {
    let input = input.trim();
    input.is_empty()
        || ["none", "never", "once"]
            .iter()
            .any(|word| input.eq_ignore_ascii_case(word))
}

/// Compile persisted human input only for scheduling, never for serialization.
pub fn event_rule(event: &Event) -> Result<Option<String>> {
    friendly_rule(
        event.rrule.as_deref().unwrap_or(""),
        event.repeat_end.as_deref().unwrap_or(""),
        event.date,
    )
}

/// Translate common human inputs to one standards-based date recurrence rule.
pub fn friendly_rule(input: &str, ending: &str, date: NaiveDate) -> Result<Option<String>> {
    ensure!(
        !input.contains(['\n', '\r']) && !ending.contains(['\n', '\r']),
        "Repeat pattern and end must each be a single line"
    );
    let input = input.trim().to_lowercase();
    if is_once(&input) {
        ensure!(
            ending.trim().is_empty(),
            "A repeat end requires a repeat pattern"
        );
        return Ok(None);
    }
    let mut rule = if input.starts_with("freq=") {
        input.to_uppercase()
    } else if input == "weekdays" {
        "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into()
    } else {
        let (pattern, days) = input
            .split_once(" on ")
            .map_or((input.as_str(), None), |(pattern, days)| {
                (pattern, Some(days))
            });
        let (frequency, interval) = match pattern {
            "daily" | "every day" => ("DAILY", 1),
            "weekly" | "every week" => ("WEEKLY", 1),
            "monthly" | "every month" => ("MONTHLY", 1),
            "yearly" | "annually" | "every year" => ("YEARLY", 1),
            other => {
                let words: Vec<_> = other.split_whitespace().collect();
                ensure!(
                    words.len() == 3 && words[0] == "every",
                    "Use daily, weekly, weekdays, monthly, yearly, or every 2 weeks"
                );
                let interval: u16 = words[1]
                    .parse()
                    .context("Repeat interval must be a positive whole number")?;
                ensure!(interval > 0, "Repeat interval must be positive");
                let frequency = match words[2].trim_end_matches('s') {
                    "day" => "DAILY",
                    "week" => "WEEKLY",
                    "month" => "MONTHLY",
                    "year" => "YEARLY",
                    _ => anyhow::bail!("Repeat intervals use days, weeks, months, or years"),
                };
                (frequency, interval)
            }
        };
        let mut rule = format!("FREQ={frequency};INTERVAL={interval}");
        if let Some(days) = days {
            ensure!(
                frequency == "WEEKLY",
                "Use 'weekly on mon,wed,fri' for specific weekdays"
            );
            let days = days
                .split(',')
                .map(|day| match day.trim() {
                    "mo" | "mon" | "monday" => Ok("MO"),
                    "tu" | "tue" | "tuesday" => Ok("TU"),
                    "we" | "wed" | "wednesday" => Ok("WE"),
                    "th" | "thu" | "thursday" => Ok("TH"),
                    "fr" | "fri" | "friday" => Ok("FR"),
                    "sa" | "sat" | "saturday" => Ok("SA"),
                    "su" | "sun" | "sunday" => Ok("SU"),
                    _ => anyhow::bail!("Unknown weekday: {day}"),
                })
                .collect::<Result<Vec<_>>>()?;
            rule.push_str(&format!(";BYDAY={}", days.join(",")));
        }
        rule
    };
    let ending = ending.trim().to_lowercase();
    if !ending.is_empty() {
        ensure!(
            !rule.contains("COUNT=") && !rule.contains("UNTIL="),
            "Specify the repeat end once"
        );
        if let Ok(count) = ending.trim_end_matches(" times").parse::<u32>() {
            ensure!(count > 0, "Occurrence count must be positive");
            rule.push_str(&format!(";COUNT={count}"));
        } else {
            let end = NaiveDate::parse_from_str(&ending, "%Y-%m-%d")
                .context("Use a repeat end date YYYY-MM-DD or a count such as 10 times")?;
            ensure!(end >= date, "Repeat end must not precede the first date");
            rule.push_str(&format!(";UNTIL={}T235959Z", end.format("%Y%m%d")));
        }
    }
    Ok(Some(rule))
}
