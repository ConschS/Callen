//! Calendar facts independent of terminal input and persistence.

use std::{collections::BTreeMap, fmt};

use anyhow::{Result, bail, ensure};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

pub type ExtraFields = BTreeMap<String, Value>;

/// Minutes since midnight. 24:00 is allowed as an end boundary only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Time(pub u16);

impl TryFrom<String> for Time {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> {
        let input = value.trim().to_ascii_lowercase();
        if let Some(clock) = input
            .strip_suffix("am")
            .or_else(|| input.strip_suffix("pm"))
        {
            let (hour, minute) = clock.trim().split_once(':').unwrap_or((clock.trim(), "0"));
            let hour: u16 = hour
                .parse()
                .map_err(|_| anyhow::anyhow!("Use a time such as 7am or 3:30pm"))?;
            let minute: u16 = minute
                .parse()
                .map_err(|_| anyhow::anyhow!("Use a time such as 7am or 3:30pm"))?;
            ensure!(
                (1..=12).contains(&hour) && minute < 60,
                "Use hours 1–12 and minutes 00–59 with am or pm"
            );
            let hour = hour % 12 + if input.ends_with("pm") { 12 } else { 0 };
            return Ok(Self(hour * 60 + minute));
        }
        // Keep the on-disk HH:MM format compatible with existing event files.
        let (hour, minute) = value
            .trim()
            .split_once(':')
            .ok_or_else(|| anyhow::anyhow!("Use a time such as 7am or 3:30pm"))?;
        ensure!(hour.len() == 2 && minute.len() == 2, "Use HH:MM for times");
        let hour: u16 = hour.parse()?;
        let minute: u16 = minute.parse()?;
        ensure!(
            hour <= 24 && minute < 60 && (hour < 24 || minute == 0),
            "Time must be between 00:00 and 24:00"
        );
        Ok(Self(hour * 60 + minute))
    }
}

impl From<Time> for String {
    fn from(time: Time) -> Self {
        format!("{:02}:{:02}", time.0 / 60, time.0 % 60)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hour = self.0 / 60 % 24;
        let period = if hour < 12 { "am" } else { "pm" };
        let display_hour = (hour + 11) % 12 + 1;
        if self.0.is_multiple_of(60) {
            write!(f, "{display_hour}{period}")
        } else {
            write!(f, "{display_hour}:{:02}{period}", self.0 % 60)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventOverride {
    pub date: NaiveDate,
    pub start: Time,
    pub end: Time,
}

impl EventOverride {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.start < self.end && self.end.0 <= 1440,
            "Event end must be after its start, within the same day"
        );
        Ok(())
    }

    pub fn duration(&self) -> u32 {
        u32::from(self.end.0 - self.start.0)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub title: String,
    pub date: NaiveDate,
    pub start: Time,
    pub end: Time,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default)]
    pub color: u8,
    /// Readable repeat input; legacy `rrule` headers remain accepted.
    #[serde(
        default,
        rename = "repeat",
        alias = "rrule",
        skip_serializing_if = "Option::is_none"
    )]
    pub rrule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_end: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skips: Vec<NaiveDate>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub overrides: BTreeMap<NaiveDate, EventOverride>,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Event {
    pub fn validate(&self) -> Result<()> {
        validate_title(&self.title)?;
        ensure!(
            self.start < self.end && self.end.0 <= 1440,
            "Event end must be after its start, within the same day"
        );
        // Reject unrecognized aliases rather than silently dropping recurrence facts.
        for key in [
            "rrule",
            "recurrence",
            "repeat",
            "repeat_end",
            "skip",
            "skips",
            "exdate",
            "rdate",
            "exrule",
            "recurrence_id",
            "recurrence-id",
            "overrides",
        ] {
            ensure!(
                !self.extra.contains_key(key),
                "Use repeat (e.g. weekly), repeat_end, skips, and overrides for recurrence; unsupported metadata: {key}"
            );
        }
        if self.is_recurring() {
            crate::recurrence::Schedule::new(self)?;
        } else {
            crate::recurrence::event_rule(self)?;
            ensure!(
                self.skips.is_empty() && self.overrides.is_empty(),
                "skips and overrides require a recurrence rule"
            );
        }
        if let Some(link) = &self.task {
            let name = link.strip_prefix("../tasks/").unwrap_or("");
            ensure!(
                name.ends_with(".md") && name.len() > 3 && !name.contains(['/', '\\']),
                "Task links must look like ../tasks/<filename>.md"
            );
        }
        Ok(())
    }

    pub fn is_recurring(&self) -> bool {
        self.rrule
            .as_deref()
            .is_some_and(|rule| !crate::recurrence::is_once(rule))
    }

    pub fn duration(&self) -> u32 {
        u32::from(self.end.0 - self.start.0)
    }

    pub fn span(&self, source_date: NaiveDate) -> EventOverride {
        self.overrides
            .get(&source_date)
            .cloned()
            .unwrap_or(EventOverride {
                date: if self.is_recurring() {
                    source_date
                } else {
                    self.date
                },
                start: self.start,
                end: self.end,
            })
    }

    pub fn set_span(&mut self, source_date: NaiveDate, span: EventOverride) -> Result<()> {
        span.validate()?;
        if self.is_recurring() {
            if span
                == (EventOverride {
                    date: source_date,
                    start: self.start,
                    end: self.end,
                })
            {
                self.overrides.remove(&source_date);
            } else {
                self.overrides.insert(source_date, span);
            }
        } else {
            self.date = span.date;
            self.start = span.start;
            self.end = span.end;
        }
        self.validate()
    }

    pub fn intersects(&self, date: NaiveDate, time: Time, step: u16) -> bool {
        self.date == date && self.start.0 < time.0.saturating_add(step) && self.end > time
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    #[default]
    Task,
    Group,
}

impl TaskKind {
    fn is_task(&self) -> bool {
        *self == Self::Task
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Task {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub minutes: u32,
    #[serde(default, skip_serializing_if = "TaskKind::is_task")]
    pub kind: TaskKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub completed: bool,
    #[serde(flatten)]
    pub extra: ExtraFields,
}

impl Task {
    pub fn validate(&self) -> Result<()> {
        validate_title(&self.title)?;
        if self.kind == TaskKind::Group {
            ensure!(
                self.minutes == 0,
                "Groups calculate their estimate from subtasks; omit minutes"
            );
            ensure!(
                !self.completed,
                "Group completion is calculated from its subtasks"
            );
        } else {
            ensure!(self.minutes > 0, "Task duration must be positive");
        }
        ensure!(
            self.deadline.is_some() || self.parent.is_some(),
            "Root tasks and groups require a deadline"
        );
        if let Some(parent) = &self.parent {
            let name = parent.strip_prefix("./").unwrap_or("");
            ensure!(
                name.ends_with(".md") && name.len() > 3 && !name.contains(['/', '\\']),
                "Parent links must look like ./<filename>.md"
            );
        }
        Ok(())
    }

    pub fn unblocked(&self, allocated: u32) -> u32 {
        if self.completed {
            0
        } else {
            self.minutes.saturating_sub(allocated)
        }
    }
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}
fn is_false(value: &bool) -> bool {
    !*value
}

fn validate_title(title: &str) -> Result<()> {
    ensure!(!title.trim().is_empty(), "A title is required");
    ensure!(
        !title.chars().any(char::is_control),
        "Titles must be a single line without control characters"
    );
    Ok(())
}

/// Accept `90`, `90m`, `2h`, or `1h 30m`. Bare numbers mean minutes.
pub fn parse_duration(input: &str) -> Result<u32> {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if let Ok(minutes) = compact.parse::<u32>() {
        ensure!(minutes > 0, "Duration must be positive");
        return Ok(minutes);
    }
    let mut number = String::new();
    let mut total = 0u32;
    for c in compact.chars() {
        if c.is_ascii_digit() {
            number.push(c);
        } else {
            let multiplier = match c {
                'h' => 60,
                'm' => 1,
                _ => bail!("Use a duration such as 1h 30m or 90m"),
            };
            let value = number
                .parse::<u32>()
                .map_err(|_| anyhow::anyhow!("A number must precede h or m"))?;
            total = value
                .checked_mul(multiplier)
                .and_then(|v| total.checked_add(v))
                .ok_or_else(|| anyhow::anyhow!("Duration is too large"))?;
            number.clear();
        }
    }
    ensure!(
        number.is_empty() && total > 0,
        "Use a positive duration such as 1h 30m"
    );
    Ok(total)
}

pub fn format_duration(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_and_boundaries() {
        assert_eq!(parse_duration("1h 30m").unwrap(), 90);
        assert_eq!(parse_duration("45").unwrap(), 45);
        for invalid in ["", "0m", "-30", "1h30", "1.5h", "999999999999h"] {
            assert!(parse_duration(invalid).is_err(), "{invalid}");
        }
        assert_eq!(Time::try_from("24:00".to_owned()).unwrap(), Time(1440));
        assert!(Time::try_from("24:01".to_owned()).is_err());
        assert!(Time::try_from("09:60".to_owned()).is_err());
        for (input, minutes, display) in [
            ("7am", 420, "7am"),
            ("3:30 PM", 930, "3:30pm"),
            ("12am", 0, "12am"),
            ("12pm", 720, "12pm"),
            ("10pm", 1320, "10pm"),
        ] {
            let time = Time::try_from(input.to_owned()).unwrap();
            assert_eq!(time, Time(minutes));
            assert_eq!(time.to_string(), display);
        }
        for invalid in ["0am", "13pm", "7:60am"] {
            assert!(Time::try_from(invalid.to_owned()).is_err());
        }
        assert_eq!(String::from(Time(1440)), "24:00");
        assert_eq!(Time(1440).to_string(), "12am");
    }
}
