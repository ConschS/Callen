use anyhow::Result;
use chrono::{Days, NaiveDate};

use crate::{
    model::{Event, Task, TaskKind, Time},
    storage::{Document, Store},
};

/// Seed only a fresh, temporary store. Real calendars are never populated implicitly.
pub fn seed(store: &mut Store, today: NaiveDate) -> Result<()> {
    store.create_task(Document {
        facts: Task {
            title: "Launch Callen".into(),
            kind: TaskKind::Group,
            deadline: Some(today + Days::new(2)),
            ..Default::default()
        },
        body: "\nBreak the project into steps, then schedule each step.\n".into(),
    })?;
    let parent = store.tasks[0].parent_link();
    store.create_task(Document {
        facts: Task {
            title: "Build the first prototype".into(),
            parent: Some(parent.clone()),
            minutes: 240,
            extra: Default::default(),
            ..Default::default()
        },
        body: "\nTry the calendar, then block out the remaining work.\n".into(),
    })?;
    let link = store
        .tasks
        .iter()
        .find(|task| task.facts().title == "Build the first prototype")
        .unwrap()
        .link();
    store.create_task(Document {
        facts: Task {
            title: "Read and take notes".into(),
            parent: Some(parent),
            minutes: 90,
            extra: Default::default(),
            ..Default::default()
        },
        body: String::new(),
    })?;
    store.create_task(Document {
        facts: Task {
            title: "Send the proposal".into(),
            deadline: Some(today - Days::new(1)),
            minutes: 30,
            extra: Default::default(),
            ..Default::default()
        },
        body: String::new(),
    })?;
    for (offset, start, end, title, color, task) in [
        (0, 540, 660, "Prototype", 2, Some(link)),
        (0, 630, 690, "Design review", 4, None),
        (0, 750, 810, "Lunch with Sam", 1, None),
        (1, 600, 690, "Reading", 3, None),
        (-1, 840, 960, "Long walk", 5, None),
    ] {
        let date = if offset < 0 {
            today - Days::new((-offset) as u64)
        } else {
            today + Days::new(offset as u64)
        };
        store.create_event(Document {
            facts: Event {
                title: title.into(),
                date,
                start: Time(start),
                end: Time(end),
                color,
                task,
                rrule: (title == "Reading").then(|| "FREQ=WEEKLY".into()),
                timezone: (title == "Reading").then(|| crate::config::Config::default().timezone),
                skips: Vec::new(),
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: "\nA sample event. Press o to edit this file.\n".into(),
        })?;
    }
    store.save()?;
    store.clear_history();
    Ok(())
}
