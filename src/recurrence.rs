//! Date-based iCalendar recurrence and concrete occurrences. Series remain one file.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use rrule::{Frequency, RRule, RRuleSet, Unvalidated};

use crate::model::{Event, Time};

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

    fn end(&self, event: &Event, start: DateTime<Tz>) -> DateTime<Tz> {
        let naive = start.date_naive().and_hms_opt(0, 0, 0).unwrap()
            + Duration::minutes(i64::from(event.end.0));
        let local = self.zone.from_local_datetime(&naive);
        local
            .earliest()
            .filter(|end| *end > start)
            .or_else(|| local.latest().filter(|end| *end > start))
            .unwrap_or_else(|| start + Duration::minutes(i64::from(event.duration())))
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
        self.visit(None, |start| {
            total = total.saturating_add((self.end(event, start) - start).num_minutes() as u32);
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
        // Time-zone conversion may move a start two dates across the date line.
        let through = to.checked_add_signed(Duration::days(2)).unwrap_or(to);
        let mut result = Vec::new();
        self.visit(Some(through), |start| {
            let source_date = start.date_naive();
            let end = self.end(event, start);
            let start = start.with_timezone(&display_zone);
            let end = end.with_timezone(&display_zone);
            let mut date = start.date_naive();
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
            true
        });
        result
    }

    pub fn nearest(
        &self,
        event: &Event,
        date: NaiveDate,
        minute: Time,
        display_zone: Tz,
        reverse: bool,
        inclusive: bool,
    ) -> Option<Occurrence> {
        let mut result = None;
        self.visit(None, |start| {
            let shown = start.with_timezone(&display_zone);
            let position = (
                shown.date_naive(),
                Time((shown.hour() * 60 + shown.minute()) as u16),
            );
            let target = (date, minute);
            let matches = if reverse {
                position < target || (inclusive && position == target)
            } else {
                position > target || (inclusive && position == target)
            };
            if matches {
                let occurrences = self.occurrences_for_start(event, start, display_zone);
                result = occurrences.into_iter().next();
                if !reverse {
                    return false;
                }
            } else if reverse && position >= target {
                return false;
            }
            true
        });
        result
    }

    fn occurrences_for_start(
        &self,
        event: &Event,
        start: DateTime<Tz>,
        display_zone: Tz,
    ) -> Vec<Occurrence> {
        let shown = start.with_timezone(&display_zone);
        let end = self.end(event, start).with_timezone(&display_zone);
        vec![Occurrence {
            source_date: start.date_naive(),
            date: shown.date_naive(),
            start: Time((shown.hour() * 60 + shown.minute()) as u16),
            end: if end.date_naive() != shown.date_naive() {
                Time(1440)
            } else {
                Time((end.hour() * 60 + end.minute()) as u16)
            },
        }]
    }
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

/// Move the series as one record; never create an edited-occurrence override.
pub fn move_event(
    event: &Event,
    source_date: NaiveDate,
    date: NaiveDate,
    start: Time,
    display_zone: Tz,
) -> Result<Event> {
    let mut moved = event.clone();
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
    let days = date - source_date;
    moved.date = event
        .date
        .checked_add_signed(days)
        .context("Date is out of the supported range")?;
    moved.start = start;
    moved.end = Time(
        start
            .0
            .checked_add(event.duration() as u16)
            .filter(|end| *end <= 1440)
            .context("The moved event must end within its source day")?,
    );
    if let Some(rule) = &event.rrule {
        let delta = days.num_days().rem_euclid(7) as usize;
        let weekdays = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
        let shift_day = |day: &str| -> Result<String> {
            let suffix = day
                .get(day.len().saturating_sub(2)..)
                .context("Invalid weekday")?;
            let index = weekdays
                .iter()
                .position(|value| *value == suffix)
                .context("Invalid weekday")?;
            Ok(format!(
                "{}{}",
                &day[..day.len() - 2],
                weekdays[(index + delta) % 7]
            ))
        };
        let mut parts = Vec::new();
        for part in rule.split(';') {
            let (key, value) = part.split_once('=').context("Invalid recurrence rule")?;
            let value = match key {
                "BYDAY" if days.num_days() != 0 => value
                    .split(',')
                    .map(shift_day)
                    .collect::<Result<Vec<_>>>()?
                    .join(","),
                "WKST" if days.num_days() != 0 => shift_day(value)?,
                "UNTIL" => {
                    let zone: Tz = event
                        .timezone
                        .as_ref()
                        .unwrap()
                        .parse()
                        .map_err(|_| anyhow::anyhow!("Invalid timezone"))?;
                    let end = chrono::NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%SZ")
                        .context("Use a UTC UNTIL value")?
                        .and_utc()
                        .with_timezone(&zone)
                        .naive_local()
                        .checked_add_signed(
                            days + Duration::minutes(i64::from(start.0) - i64::from(event.start.0)),
                        )
                        .context("Repeat end is out of range")?;
                    zone.from_local_datetime(&end)
                        .earliest()
                        .context("Moved repeat end does not exist in its timezone")?
                        .with_timezone(&Utc)
                        .format("%Y%m%dT%H%M%SZ")
                        .to_string()
                }
                _ => value.to_owned(),
            };
            parts.push(format!("{key}={value}"));
        }
        if rule.contains("FREQ=WEEKLY") && !rule.contains("WKST=") && delta != 0 {
            parts.push(format!("WKST={}", weekdays[delta]));
        }
        moved.rrule = Some(parts.join(";"));
        moved.skips = event
            .skips
            .iter()
            .map(|date| {
                date.checked_add_signed(days)
                    .context("Skipped date is out of range")
            })
            .collect::<Result<Vec<_>>>()?;
    }
    moved.validate().context("Destination must fit the series rule; edit the series with o, or skip this occurrence and create a separate event")?;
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
