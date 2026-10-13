//! Date-based iCalendar recurrence and concrete occurrences. Series remain one file.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use rrule::{Frequency, RRule, RRuleSet, Unvalidated};

use crate::model::{Event, EventOverride, Time};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// The date in the series' time zone; this is the identity used by skips.
    pub source_date: NaiveDate,
    pub date: NaiveDate,
    pub start: Time,
    pub end: Time,
}

pub struct Schedule {
    set: RRuleSet,
    count: Option<u32>,
    zone: Tz,
    skips: BTreeSet<NaiveDate>,
    start: Time,
}

pub fn datetime(zone: Tz, date: NaiveDate, time: Time) -> Result<DateTime<Tz>> {
    let naive = date
        .and_hms_opt(u32::from(time.0 / 60), u32::from(time.0 % 60), 0)
        .context("Invalid start time")?;
    zone.from_local_datetime(&naive)
        .earliest()
        .context("This local time does not exist because the clocks change; choose another time")
}

impl Schedule {
    pub fn new(event: &Event) -> Result<Self> {
        let text = event.rrule.as_deref().context("No recurrence rule")?;
        ensure!(!text.contains(['\n', '\r']), "rrule must be a single rule");
        let mut keys = BTreeSet::new();
        for part in text.split(';') {
            let (key, value) = part
                .split_once('=')
                .context("Use a valid RRULE, such as FREQ=WEEKLY")?;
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
        let zone: Tz = event
            .timezone
            .as_deref()
            .context("Recurring events require a timezone (e.g. America/Vancouver)")?
            .parse()
            .map_err(|_| {
                anyhow::anyhow!("Use an IANA timezone, such as America/Vancouver or UTC")
            })?;
        let dt_start = datetime(zone, event.date, event.start)?;
        rule.clone()
            .validate(dt_start.with_timezone(&rrule::Tz::from(zone)))
            .context("Invalid recurrence rule")?;
        // Count real local occurrences ourselves: the library shifts nonexistent
        // spring-forward times. Those must instead be omitted, without using COUNT.
        let without_count = text
            .split(';')
            .filter(|part| !part.starts_with("COUNT="))
            .collect::<Vec<_>>()
            .join(";");
        let rule: RRule<Unvalidated> = without_count.parse()?;
        let set = RRuleSet::new(dt_start.with_timezone(&rrule::Tz::from(zone)))
            .rrule(rule.validate(dt_start.with_timezone(&rrule::Tz::from(zone)))?);
        let schedule = Self {
            set,
            count: text.parse::<RRule<Unvalidated>>()?.get_count(),
            zone,
            skips: event.skips.iter().copied().collect(),
            start: event.start,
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
                datetime(zone, span.date, span.start)?;
            }
            schedule.visit(Some(*last), |start| {
                remaining.remove(&start.date_naive());
                !remaining.is_empty()
            });
            ensure!(
                remaining.is_empty(),
                "An override must refer to an existing occurrence of this series"
            );
        }
        Ok(schedule)
    }

    /// Visit real occurrences, counting before applying skips (EXDATE semantics).
    fn visit(&self, through: Option<NaiveDate>, mut visitor: impl FnMut(DateTime<Tz>) -> bool) {
        let mut count = 0;
        for generated in &self.set.clone().limit() {
            let generated = generated.with_timezone(&self.zone);
            if through.is_some_and(|date| generated.date_naive() > date) {
                break;
            }
            if generated.hour() * 60 + generated.minute() != u32::from(self.start.0) {
                continue;
            }
            count += 1;
            if self.count.is_some_and(|limit| count > limit) {
                break;
            }
            if !self.skips.contains(&generated.date_naive()) && !visitor(generated) {
                break;
            }
        }
    }

    pub fn bounds(
        &self,
        event: &Event,
        source_date: NaiveDate,
    ) -> Result<(DateTime<Tz>, DateTime<Tz>)> {
        let span = event.span(source_date);
        let start = datetime(self.zone, span.date, span.start)?;
        let naive =
            span.date.and_hms_opt(0, 0, 0).unwrap() + Duration::minutes(i64::from(span.end.0));
        let local = self.zone.from_local_datetime(&naive);
        let end = local
            .earliest()
            .filter(|end| *end > start)
            .or_else(|| local.latest().filter(|end| *end > start))
            .unwrap_or_else(|| start + Duration::minutes(i64::from(span.duration())));
        Ok((start, end))
    }

    pub fn allocation(&self, event: &Event) -> u32 {
        let bounded = self.count.is_some()
            || self
                .set
                .get_rrule()
                .iter()
                .any(|rule| rule.get_until().is_some());
        if !bounded {
            let mut exists = false;
            self.visit(None, |_| {
                exists = true;
                false
            });
            return if exists { u32::MAX } else { 0 };
        }
        let mut total = 0u32;
        self.visit(None, |original| {
            let (start, end) = self
                .bounds(event, original.date_naive())
                .expect("validated occurrence");
            total = total.saturating_add((end - start).num_minutes() as u32);
            total < u32::MAX
        });
        total
    }

    pub fn occurrences(
        &self,
        event: &Event,
        from: NaiveDate,
        to: NaiveDate,
        display_zone: Tz,
    ) -> Vec<Occurrence> {
        let through = to.checked_add_signed(Duration::days(2)).unwrap_or(to);
        let mut result = Vec::new();
        self.visit(Some(through), |original| {
            let source_date = original.date_naive();
            if !event.overrides.contains_key(&source_date) {
                result.extend(self.fragments(event, source_date, from, to, display_zone));
            }
            true
        });
        // Exceptions can move either direction, far outside their original week.
        for source_date in event.overrides.keys() {
            result.extend(self.fragments(event, *source_date, from, to, display_zone));
        }
        result.sort_by_key(|occ| (occ.date, occ.start, occ.source_date));
        result
    }

    fn fragments(
        &self,
        event: &Event,
        source_date: NaiveDate,
        from: NaiveDate,
        to: NaiveDate,
        zone: Tz,
    ) -> Vec<Occurrence> {
        let (start, end) = self
            .bounds(event, source_date)
            .expect("validated occurrence");
        split_occurrence(source_date, start, end, from, to, zone)
    }

    pub fn nearest(
        &self,
        event: &Event,
        target: (NaiveDate, Time, Option<NaiveDate>),
        zone: Tz,
        reverse: bool,
        inclusive: bool,
    ) -> Option<Occurrence> {
        let primary = |source_date| {
            let (start, end) = self
                .bounds(event, source_date)
                .expect("validated occurrence");
            let date = start.with_timezone(&zone).date_naive();
            split_occurrence(source_date, start, end, date, date, zone)
                .into_iter()
                .next()
        };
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
        self.visit(None, |original| {
            if event.overrides.contains_key(&original.date_naive()) {
                return true;
            }
            let Some(occ) = primary(original.date_naive()) else {
                return true;
            };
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
            if let Some(occ) = primary(*source_date)
                && matches(&occ)
            {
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

fn split_occurrence(
    source_date: NaiveDate,
    start: DateTime<Tz>,
    end: DateTime<Tz>,
    from: NaiveDate,
    to: NaiveDate,
    zone: Tz,
) -> Vec<Occurrence> {
    let start = start.with_timezone(&zone);
    let end = end.with_timezone(&zone);
    let mut date = start.date_naive();
    let mut result = Vec::new();
    while date <= end.date_naive() {
        let first = if date == start.date_naive() {
            (start.hour() * 60 + start.minute()) as u16
        } else {
            0
        };
        let last = if date == end.date_naive() {
            (end.hour() * 60 + end.minute()) as u16
        } else {
            1440
        };
        if first < last && (from..=to).contains(&date) {
            result.push(Occurrence {
                source_date,
                date,
                start: Time(first),
                end: Time(last),
            });
        }
        let Some(next) = date.succ_opt() else {
            break;
        };
        date = next;
    }
    result
}

pub fn occurrences(
    event: &Event,
    from: NaiveDate,
    to: NaiveDate,
    display_zone: Tz,
) -> Result<Vec<Occurrence>> {
    if event.rrule.is_some() {
        return Ok(Schedule::new(event)?.occurrences(event, from, to, display_zone));
    }
    Ok(if (from..=to).contains(&event.date) {
        vec![Occurrence {
            source_date: event.date,
            date: event.date,
            start: event.start,
            end: event.end,
        }]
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
    display_zone: Tz,
) -> Result<Event> {
    let previous = event.span(source_date);
    let (date, start) = if let Some(zone) = &event.timezone {
        let zone: Tz = zone
            .parse()
            .map_err(|_| anyhow::anyhow!("Invalid series timezone"))?;
        let target = datetime(display_zone, date, start)?.with_timezone(&zone);
        (
            target.date_naive(),
            Time((target.hour() * 60 + target.minute()) as u16),
        )
    } else {
        (date, start)
    };
    let end = Time(
        start
            .0
            .checked_add(previous.duration() as u16)
            .filter(|end| *end <= 1440)
            .context("The moved event must end within its source day")?,
    );
    let mut moved = event.clone();
    moved.set_span(source_date, EventOverride { date, start, end })?;
    Ok(moved)
}

/// Translate common human inputs to one standards-based date recurrence rule.
pub fn friendly_rule(
    input: &str,
    ending: &str,
    date: NaiveDate,
    zone: &str,
) -> Result<Option<String>> {
    let input = input.trim().to_lowercase();
    if input.is_empty() || matches!(input.as_str(), "none" | "never" | "once") {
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
    let ending = ending.trim();
    if !ending.is_empty() {
        ensure!(
            !rule.contains("COUNT=") && !rule.contains("UNTIL="),
            "Specify the repeat end once"
        );
        if let Ok(count) = ending.trim_end_matches(" times").parse::<u32>() {
            ensure!(count > 0, "Occurrence count must be positive");
            rule.push_str(&format!(";COUNT={count}"));
        } else {
            let end = NaiveDate::parse_from_str(ending, "%Y-%m-%d")
                .context("Use a repeat end date YYYY-MM-DD or a count such as 10 times")?;
            ensure!(end >= date, "Repeat end must not precede the first date");
            let zone: Tz = zone
                .parse()
                .map_err(|_| anyhow::anyhow!("Use an IANA timezone"))?;
            let until = zone
                .from_local_datetime(&end.and_hms_opt(23, 59, 59).unwrap())
                .latest()
                .context("Repeat end date does not exist in this timezone")?
                .with_timezone(&Utc);
            rule.push_str(&format!(";UNTIL={}", until.format("%Y%m%dT%H%M%SZ")));
        }
    }
    Ok(Some(rule))
}
