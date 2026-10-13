//! Small, explicit creation forms; parsing is shared with file validation.

use anyhow::{Context, Result, ensure};
use chrono::{Datelike, Local, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use uuid::Uuid;

use crate::{
    model::{Event, Task, TaskKind, Time, parse_duration},
    storage::Document,
};

#[derive(Clone, Debug)]
pub struct Field {
    pub label: &'static str,
    pub value: String,
}

#[derive(Clone, Debug)]
pub enum Kind {
    Event { task: Option<String> },
    Task { parent: Option<String> },
    GoToDate,
    Search,
    Command,
}

#[derive(Clone, Debug)]
pub struct Form {
    pub kind: Kind,
    pub fields: Vec<Field>,
    pub active: usize,
    pub error: Option<String>,
}

pub enum Submission {
    Event(Document<Event>),
    Task(Document<Task>),
    GoToDate(NaiveDate),
    Search(String),
    Command(String),
}

impl Form {
    pub fn command() -> Self {
        Self {
            kind: Kind::Command,
            fields: vec![Field {
                label: "Command",
                value: String::new(),
            }],
            active: 0,
            error: None,
        }
    }

    pub fn search() -> Self {
        Self {
            kind: Kind::Search,
            fields: vec![Field {
                label: "Title contains",
                value: String::new(),
            }],
            active: 0,
            error: None,
        }
    }

    pub fn go_to_date() -> Self {
        Self {
            kind: Kind::GoToDate,
            fields: vec![Field {
                label: "Date (MM-DD or YYYY-MM-DD)",
                value: String::new(),
            }],
            active: 0,
            error: None,
        }
    }

    pub fn event_span(
        date: NaiveDate,
        start: Time,
        end: Time,
        task: Option<(String, String, u32)>,
    ) -> Self {
        let mut form = Self::event(date, start, task);
        form.fields[3].value = format!("{}m", end.0 - start.0);
        form
    }

    pub fn event(date: NaiveDate, start: Time, task: Option<(String, String, u32)>) -> Self {
        let (link, title, minutes) = match task {
            Some((link, title, minutes)) => (Some(link), title, minutes.clamp(1, 60)),
            None => (None, String::new(), 60),
        };
        Self {
            kind: Kind::Event { task: link },
            fields: vec![
                Field {
                    label: "Title",
                    value: title,
                },
                Field {
                    label: "Date (MM-DD or YYYY-MM-DD)",
                    value: date.to_string(),
                },
                Field {
                    label: "Start (e.g. 7am or 3:30pm)",
                    value: start.to_string(),
                },
                Field {
                    label: "Length (1h 30m) or end (3:30pm)",
                    value: format!("{}m", minutes.min(u32::from(1440 - start.0))),
                },
                Field {
                    label: "Description (optional)",
                    value: String::new(),
                },
                Field {
                    label: "Repeat (daily, weekly, weekdays, monthly, yearly)",
                    value: String::new(),
                },
                Field {
                    label: "Repeat end (YYYY-MM-DD or 10 times; blank forever)",
                    value: String::new(),
                },
                Field {
                    label: "Time zone for repeating events",
                    value: crate::config::Config::default().timezone,
                },
            ],
            active: 0,
            error: None,
        }
    }

    pub fn task(date: NaiveDate) -> Self {
        Self::subtask(date, None)
    }

    pub fn subtask(date: NaiveDate, parent: Option<String>) -> Self {
        let child = parent.is_some();
        Self {
            kind: Kind::Task { parent },
            fields: vec![
                Field {
                    label: "Title",
                    value: String::new(),
                },
                Field {
                    label: "Deadline (blank inherits parent)",
                    value: if child {
                        String::new()
                    } else {
                        date.to_string()
                    },
                },
                Field {
                    label: "Estimated time (e.g. 2h)",
                    value: "1h".into(),
                },
                Field {
                    label: "Description (optional)",
                    value: String::new(),
                },
                Field {
                    label: "Type (task or group; group ignores estimate)",
                    value: "task".into(),
                },
            ],
            active: 0,
            error: None,
        }
    }

    pub fn input(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Tab | KeyCode::Down => self.active = (self.active + 1) % self.fields.len(),
            KeyCode::BackTab | KeyCode::Up => {
                self.active = (self.active + self.fields.len() - 1) % self.fields.len()
            }
            KeyCode::Backspace => {
                self.fields[self.active].value.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.fields[self.active].value.clear()
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && !c.is_control() =>
            {
                self.fields[self.active].value.push(c)
            }
            _ => (),
        }
        self.error = None;
    }

    pub fn submit(&self) -> Result<Submission> {
        let value = |i: usize| self.fields[i].value.trim();
        if matches!(self.kind, Kind::Command) {
            return Ok(Submission::Command(value(0).to_owned()));
        }
        if matches!(self.kind, Kind::Search) {
            ensure!(!value(0).is_empty(), "Enter a title to search for");
            return Ok(Submission::Search(value(0).to_owned()));
        }
        let date_field = if matches!(self.kind, Kind::GoToDate) {
            0
        } else {
            1
        };
        let input = value(date_field);
        let date_text = if input.split('-').count() == 2 {
            format!("{}-{input}", Local::now().year())
        } else {
            input.to_owned()
        };
        let date = if input.is_empty() && matches!(&self.kind, Kind::Task { parent: Some(_) }) {
            None
        } else {
            Some(
                NaiveDate::parse_from_str(&date_text, "%Y-%m-%d")
                    .context("Use a valid date: MM-DD (this year) or YYYY-MM-DD")?,
            )
        };
        match &self.kind {
            Kind::Search | Kind::Command => unreachable!("handled before date parsing"),
            Kind::GoToDate => Ok(Submission::GoToDate(date.unwrap())),
            Kind::Event { task } => {
                let date = date.unwrap();
                let start = Time::try_from(value(2).to_owned())?;
                let length = value(3).to_ascii_lowercase();
                let end =
                    if length.contains(':') || length.ends_with("am") || length.ends_with("pm") {
                        let end = Time::try_from(length)?;
                        // Midnight as an end time denotes the end of this day.
                        if end == Time(0) { Time(1440) } else { end }
                    } else {
                        let end = u32::from(start.0)
                            .checked_add(parse_duration(value(3))?)
                            .context("Duration is too large")?;
                        ensure!(
                            end <= 1440,
                            "Events must end by midnight; split overnight events into two files"
                        );
                        Time(end as u16)
                    };
                let rrule = crate::recurrence::friendly_rule(value(5), value(6), date, value(7))?;
                let timezone = rrule.as_ref().map(|_| value(7).to_owned());
                let facts = Event {
                    title: value(0).into(),
                    date,
                    start,
                    end,
                    task: task.clone(),
                    color: Uuid::new_v4().as_bytes()[0] % 8,
                    rrule,
                    timezone,
                    skips: Vec::new(),
                    overrides: Default::default(),
                    extra: Default::default(),
                };
                facts.validate()?;
                Ok(Submission::Event(Document {
                    facts,
                    body: body(value(4)),
                }))
            }
            Kind::Task { parent } => {
                let kind = match value(4) {
                    "task" => TaskKind::Task,
                    "group" => TaskKind::Group,
                    _ => anyhow::bail!("Type must be task or group"),
                };
                let facts = Task {
                    title: value(0).into(),
                    deadline: date,
                    minutes: if kind == TaskKind::Group {
                        0
                    } else {
                        parse_duration(value(2))?
                    },
                    kind,
                    parent: parent.clone(),
                    completed: false,
                    extra: Default::default(),
                };
                facts.validate()?;
                Ok(Submission::Task(Document {
                    facts,
                    body: body(value(3)),
                }))
            }
        }
    }
}

fn body(description: &str) -> String {
    if description.is_empty() {
        String::new()
    } else {
        format!("\n{description}\n")
    }
}
