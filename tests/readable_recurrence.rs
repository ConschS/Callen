//! Markdown and the creation form share readable recurrence inputs.
use std::{fs, process::Command};

use callen::{
    app::{App, Mode},
    config::Config,
    form::{Form, Submission},
    model::{Event, Task, Time},
    recurrence::{self, Schedule},
    storage::{Document, Store},
};
use chrono::{Days, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 9, 21).unwrap()
}
fn raw(repeat: &str) -> String {
    format!(
        "---\n# User formatting\ntitle: Work\ndate: 2026-09-21\nstart: '07:00'\nend: '08:00'\ncolor: 2\n{repeat}owner: Me\n---\n\nKeep **notes**.\n"
    )
}
fn key(app: &mut App, ch: char) {
    app.handle(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::NONE))
        .unwrap();
}

#[test]
fn files_and_forms_preserve_the_same_readable_patterns_and_endings() {
    for (pattern, ending) in [
        ("weekly", "3 times"),
        ("Daily", "2026-09-23"),
        ("weekdays", "5 times"),
        ("every 2 weeks", "3 times"),
        ("weekly on mon,wed,fri", "6 times"),
        ("monthly", "3 times"),
        ("yearly", "3 times"),
        ("Weekly on Monday, Wednesday", "4 TIMES"),
    ] {
        let mut form = Form::event(date(), Time(420), None);
        form.fields[0].value = "Work".into();
        form.fields[5].value = pattern.into();
        form.fields[6].value = ending.into();
        let Submission::Event(document) = form.submit().unwrap() else {
            panic!()
        };
        let encoded = document.encode().unwrap();
        assert!(encoded.contains(&format!("repeat: {pattern}\n")));
        assert!(encoded.contains(&format!("repeat_end: {ending}\n")));
        assert!(!encoded.contains("FREQ="));
        let from_file =
            Document::<Event>::parse(&raw(&format!("repeat: {pattern}\nrepeat_end: {ending}\n")))
                .unwrap();
        from_file.facts.validate().unwrap();
        assert_eq!(from_file.facts.rrule.as_deref(), Some(pattern));
        let through = date() + Days::new(1100);
        assert_eq!(
            recurrence::occurrences(&from_file.facts, date(), through).unwrap(),
            recurrence::occurrences(&document.facts, date(), through).unwrap(),
        );
        let mut compiled = from_file.facts.clone();
        compiled.rrule = recurrence::event_rule(&from_file.facts).unwrap();
        compiled.repeat_end = None;
        assert_eq!(
            Schedule::new(&from_file.facts)
                .unwrap()
                .allocation(&from_file.facts),
            Schedule::new(&compiled).unwrap().allocation(&compiled),
        );
    }
}

#[test]
fn readable_monthly_and_yearly_patterns_omit_invalid_dates_like_existing_rules() {
    for (start, pattern, expected) in [
        (
            "2026-01-31",
            "monthly",
            ["2026-01-31", "2026-03-31", "2026-05-31"],
        ),
        (
            "2024-02-29",
            "yearly",
            ["2024-02-29", "2028-02-29", "2032-02-29"],
        ),
    ] {
        let mut document =
            Document::<Event>::parse(&raw(&format!("repeat: {pattern}\nrepeat_end: 3 times\n")))
                .unwrap();
        document.facts.date = start.parse().unwrap();
        document.facts.validate().unwrap();
        let through = expected[2].parse().unwrap();
        let actual =
            recurrence::occurrences(&document.facts, document.facts.date, through).unwrap();
        assert_eq!(
            actual.iter().map(|occ| occ.date).collect::<Vec<_>>(),
            expected.map(|date| date.parse::<NaiveDate>().unwrap())
        );
    }
}

#[test]
fn weekly_in_the_legacy_rrule_header_also_loads_and_passes_cli_check() {
    for header in [
        "repeat: weekly\n",
        "rrule: weekly\n",
        "rrule: FREQ=WEEKLY\n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().into()).unwrap();
        let path = dir.path().join("events/Work.md");
        let original = raw(header);
        fs::write(&path, &original).unwrap();
        store.reload().unwrap();
        assert!(store.events[0].facts().is_recurring());
        assert_eq!(
            recurrence::occurrences(store.events[0].facts(), date(), date() + Days::new(14))
                .unwrap()
                .len(),
            3
        );
        let shown = store.editor_text(&path).unwrap();
        store
            .editor_finished(&path, original.clone(), Some(shown))
            .unwrap();
        assert!(!store.has_unsaved_changes());
        assert!(!store.undo().unwrap());
        store.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let check = Command::new(env!("CARGO_BIN_EXE_callen"))
            .args(["--data-dir", dir.path().to_str().unwrap(), "--check"])
            .output()
            .unwrap();
        assert!(
            check.status.success(),
            "{}",
            String::from_utf8_lossy(&check.stderr)
        );
    }
}

#[test]
fn human_series_move_resize_skip_save_and_history_keep_allocation_and_readable_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path().into()).unwrap();
    store
        .create_task(Document {
            facts: Task {
                title: "Project".into(),
                deadline: Some(date()),
                minutes: 600,
                ..Default::default()
            },
            body: String::new(),
        })
        .unwrap();
    store.save().unwrap();
    let path = dir.path().join("events/Work.md");
    let original = raw("repeat: weekly\nrepeat_end: 3 times\ntask: ../tasks/Project.md\n");
    fs::write(&path, &original).unwrap();
    store.reload().unwrap();
    let mut app = App::new(store, Config::default(), date());
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 180);
    assert_eq!(
        app.occurrences(date(), date() + Days::new(14))
            .unwrap()
            .len(),
        3
    );
    for ch in "mljm".chars() {
        key(&mut app, ch);
    }
    assert_eq!(app.store.events[0].facts().date, date());
    assert_eq!(app.store.events[0].facts().overrides.len(), 1);
    for ch in "e l ".chars() {
        key(&mut app, ch);
    }
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 195);
    key(&mut app, 'd');
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 120);
    assert_eq!(
        app.occurrences(date(), date() + Days::new(14))
            .unwrap()
            .len(),
        2
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let edited = app.store.raw(&path).unwrap();
    assert!(edited.contains("repeat: weekly\nrepeat_end: 3 times\n"));
    assert!(edited.contains("owner: Me"));
    assert!(edited.ends_with("Keep **notes**.\n"));
    assert!(!edited.contains("FREQ="));
    app.store.save().unwrap();
    let reopened = Store::open(dir.path().into()).unwrap();
    assert_eq!(reopened.allocated(&reopened.tasks[0]), 120);
    for _ in 0..3 {
        key(&mut app, 'u');
    }
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 180);
    for _ in 0..3 {
        assert!(app.store.redo().unwrap());
    }
    assert_eq!(app.store.raw(&path).unwrap(), edited);
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn manually_editing_repeat_reloads_and_editor_changes_stay_pending_and_undoable() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(dir.path().into()).unwrap();
    let path = dir.path().join("events/Work.md");
    fs::write(&path, raw("repeat: weekly\nrepeat_end: 3 times\n")).unwrap();
    store.reload().unwrap();
    let daily = raw("repeat: daily\nrepeat_end: 2026-09-23\n");
    fs::write(&path, &daily).unwrap();
    store.reload().unwrap();
    assert_eq!(
        recurrence::occurrences(store.events[0].facts(), date(), date() + Days::new(2))
            .unwrap()
            .len(),
        3
    );
    let changed = daily.replace("repeat: daily", "repeat: weekdays");
    store
        .editor_finished(&path, daily.clone(), Some(changed.clone()))
        .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), daily);
    assert_eq!(store.events[0].facts().rrule.as_deref(), Some("weekdays"));
    assert!(store.undo().unwrap());
    assert_eq!(store.raw(&path).unwrap(), daily);
    assert!(store.redo().unwrap());
    store.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), changed);
}

#[test]
fn no_repeat_words_behave_as_one_off_events_in_forms_files_and_controls() {
    for pattern in ["none", "once", "never", "NONE", ""] {
        let mut form = Form::event(date(), Time(420), None);
        form.fields[0].value = "Work".into();
        form.fields[5].value = pattern.into();
        let Submission::Event(document) = form.submit().unwrap() else {
            panic!()
        };
        assert!(!document.facts.is_recurring());
        assert!(!document.encode().unwrap().contains("repeat:"));
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().into()).unwrap();
        let path = dir.path().join("events/Work.md");
        let original = raw(&format!("repeat: '{pattern}'\n"));
        fs::write(&path, &original).unwrap();
        store.reload().unwrap();
        assert!(!store.events[0].facts().is_recurring());
        let mut app = App::new(store, Config::default(), date());
        assert_eq!(
            app.occurrences(date(), date() + Days::new(14))
                .unwrap()
                .len(),
            1
        );
        for ch in "mlm".chars() {
            key(&mut app, ch);
        }
        assert!(app.store.events[0].facts().overrides.is_empty());
        assert_eq!(app.store.events[0].facts().start, Time(435));
        key(&mut app, 'd');
        assert!(app.store.events.is_empty());
        assert!(matches!(app.mode, Mode::Browse));
        key(&mut app, 'u');
        key(&mut app, 'u');
        assert_eq!(app.store.raw(&path).unwrap(), original);
    }
}

#[test]
fn malformed_and_conflicting_repeat_metadata_never_silently_becomes_a_oneoff() {
    for header in [
        "repeat: weekly\nrrule: FREQ=DAILY\n",
        "repeat: weakly\n",
        "repeat: every 0 weeks\n",
        "repeat_end: 3 times\n",
        "repeat: none\nrepeat_end: 3 times\n",
        "repeat: weekly\nrepeat_end: 0 times\n",
        "repeat: weekly\nrepeat_end: yesterday\n",
        "repeat: weekly\nrepeat_end: 2026-09-20\n",
        "repeat: FREQ=WEEKLY;COUNT=3\nrepeat_end: 3 times\n",
        "repeat: none\nskips: [2026-09-21]\n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().into()).unwrap();
        let path = dir.path().join("events/Work.md");
        let original = raw("repeat: weekly\n");
        fs::write(&path, &original).unwrap();
        store.reload().unwrap();
        assert!(
            store
                .editor_finished(&path, original.clone(), Some(raw(header)))
                .is_err(),
            "{header}"
        );
        assert!(store.save().is_err(), "{header}");
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert!(store.undo().unwrap());
        assert_eq!(store.raw(&path).unwrap(), original);
    }
}
