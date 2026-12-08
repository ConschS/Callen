//! Session redo shares undo's byte-exact, conflict-checked storage contract.
use std::fs;

use callen::{
    app::{App, Mode},
    config::Config,
    model::{Task, TaskKind, Time},
    storage::{Document, Store},
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 10, 12).unwrap();
    (dir, App::new(store, Config::default(), date))
}
fn key(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}
fn send(app: &mut App, text: &str) {
    for ch in text.chars() {
        key(app, KeyCode::Char(ch));
    }
}
fn redo(app: &mut App) {
    app.handle(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL))
        .unwrap();
}
fn event(app: &mut App) -> std::path::PathBuf {
    send(app, "aaDraft");
    key(app, KeyCode::Enter);
    app.store.save().unwrap();
    app.store.clear_history();
    app.store.events[0].path.clone()
}

#[test]
fn redo_replays_multiple_changes_across_saves_without_writing_early() {
    let (dir, mut app) = app();
    assert!(!app.store.redo().unwrap());
    let path = event(&mut app);
    let original = fs::read_to_string(&path).unwrap();
    send(&mut app, " l ");
    let stretched = app.store.raw(&path).unwrap();
    send(&mut app, "d");
    send(&mut app, "uu");
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert!(!app.store.has_unsaved_changes());
    redo(&mut app);
    assert_eq!(app.store.raw(&path).unwrap(), stretched);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    app.store.save().unwrap();
    redo(&mut app);
    assert!(app.store.events.is_empty());
    assert!(path.exists());
    app.store.save().unwrap();
    assert!(!path.exists());
    send(&mut app, "u");
    assert_eq!(app.store.raw(&path).unwrap(), stretched);
    app.store.save().unwrap();
    redo(&mut app);
    assert!(app.store.events.is_empty());
    app.store.save().unwrap();
    assert!(Store::open(dir.path().into()).unwrap().events.is_empty());
}

#[test]
fn new_edits_clear_redo_but_navigation_saves_reload_and_failed_edits_do_not() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    send(&mut app, " l u");
    send(&mut app, "lh");
    app.store.save().unwrap();
    send(&mut app, "r");
    let mut invalid = app.store.events[0].document.clone();
    invalid.facts.end = Time(0);
    assert!(app.store.update_event(&path, invalid).is_err());
    assert!(app.store.redo().unwrap());
    send(&mut app, "u");
    // No-op edits and merely viewing the editor copy must not discard redo.
    app.store
        .update_event(&path, app.store.events[0].document.clone())
        .unwrap();
    let original = app.store.raw(&path).unwrap();
    app.store
        .editor_finished(&path, original.clone(), Some(original))
        .unwrap();
    assert!(app.store.redo().unwrap());
    send(&mut app, "ubd");
    assert!(!app.store.redo().unwrap());
    send(&mut app, "u");
    app.store.clear_history();
    assert!(!app.store.redo().unwrap());
    assert!(!app.store.undo().unwrap());
}

#[test]
fn redo_during_stretch_follows_boundary_and_refreshes_occurrences() {
    let (_dir, mut app) = app();
    event(&mut app);
    let original_end = app.store.events[0].facts().end;
    app.occurrences(app.date, app.date).unwrap();
    send(&mut app, "e lu");
    redo(&mut app);
    assert!(matches!(app.mode, Mode::Stretch { .. }));
    assert_eq!(app.store.events[0].facts().end, Time(original_end.0 + 15));
    assert_eq!(app.time, original_end);
    assert_eq!(
        app.occurrences(app.date, app.date).unwrap()[0]
            .occurrence
            .end,
        Time(original_end.0 + 15)
    );
    send(&mut app, "u");
    assert_eq!(app.store.events[0].facts().end, original_end);
}

#[test]
fn redo_restores_settings_and_show_completed_visibility() {
    let (_dir, mut app) = app();
    send(&mut app, ":set editor vi");
    key(&mut app, KeyCode::Enter);
    send(&mut app, ":set show-completed true");
    key(&mut app, KeyCode::Enter);
    send(&mut app, "uu");
    assert!(!app.config.show_completed);
    assert_ne!(app.config.editor.as_deref(), Some("vi"));
    redo(&mut app);
    assert_eq!(app.config.editor.as_deref(), Some("vi"));
    redo(&mut app);
    assert!(app.config.show_completed);
}

#[test]
fn redo_of_group_deletion_is_atomic_and_preserves_linked_allocation() {
    let (dir, mut app) = app();
    for (title, kind, parent) in [
        ("Project", TaskKind::Group, None),
        ("Draft", TaskKind::Task, Some("./Project.md")),
    ] {
        app.store
            .create_task(Document {
                facts: Task {
                    title: title.into(),
                    kind,
                    parent: parent.map(String::from),
                    deadline: parent.is_none().then_some(app.date),
                    minutes: if parent.is_some() { 120 } else { 0 },
                    ..Default::default()
                },
                body: "\nKeep **notes**.\n".into(),
            })
            .unwrap();
    }
    send(&mut app, "tljA");
    key(&mut app, KeyCode::Enter);
    app.store.save().unwrap();
    let event = app.store.events[0].clone();
    let originals: Vec<_> = app
        .store
        .tasks
        .iter()
        .map(|t| (t.path.clone(), fs::read(&t.path).unwrap()))
        .collect();
    app.store.clear_history();
    send(&mut app, "thDu");
    assert_eq!(app.store.tasks.len(), 2);
    let (child_path, child_bytes) = &originals[1];
    fs::write(child_path, "external child edit").unwrap();
    assert!(app.store.redo().is_err());
    assert_eq!(app.store.tasks.len(), 2, "failed redo must be atomic");
    assert!(!app.store.has_unsaved_changes());
    fs::write(child_path, child_bytes).unwrap();
    redo(&mut app);
    assert!(app.store.tasks.is_empty());
    assert_eq!(
        app.store.raw(&event.path).unwrap(),
        fs::read_to_string(&event.path).unwrap()
    );
    assert_eq!(app.store.events[0].facts().task, event.facts().task);
    app.store.save().unwrap();
    send(&mut app, "u");
    for (path, bytes) in originals {
        assert_eq!(app.store.raw(&path).unwrap().as_bytes(), bytes);
    }
    let task = app
        .store
        .tasks
        .iter()
        .find(|t| t.facts().kind == TaskKind::Task)
        .unwrap();
    assert_eq!(app.store.allocated(task), 120);
    app.store.save().unwrap();
    assert_eq!(Store::open(dir.path().into()).unwrap().tasks.len(), 2);
}

#[test]
fn failed_redo_keeps_history_and_never_overwrites_external_changes() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    let original = fs::read_to_string(&path).unwrap();
    send(&mut app, " l u");
    fs::write(&path, "external change").unwrap();
    assert!(app.store.redo().is_err());
    assert!(!app.store.has_unsaved_changes());
    assert_eq!(fs::read_to_string(&path).unwrap(), "external change");
    fs::write(&path, original).unwrap();
    assert!(app.store.redo().unwrap());
    assert!(app.store.undo().unwrap());
}

#[test]
fn redo_can_revisit_invalid_editor_drafts_and_repairs_without_saving_them() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    let original = app.store.raw(&path).unwrap();
    let invalid = "---\ntitle: [broken\n---\n".to_owned();
    assert!(
        app.store
            .editor_finished(&path, original.clone(), Some(invalid.clone()))
            .is_err()
    );
    let repaired = original.replace("Draft", "Repaired");
    app.store
        .editor_finished(&path, invalid.clone(), Some(repaired.clone()))
        .unwrap();
    send(&mut app, "uu");
    redo(&mut app);
    assert_eq!(app.store.raw(&path).unwrap(), invalid);
    assert!(app.store.save().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    redo(&mut app);
    assert_eq!(app.store.raw(&path).unwrap(), repaired);
    assert_eq!(app.store.events[0].facts().title, "Repaired");
    app.store.save().unwrap();
}

#[test]
fn redo_creation_and_recurring_skip_refresh_task_allocation_and_occurrences() {
    let (dir, mut app) = app();
    app.store
        .create_task(Document {
            facts: Task {
                title: "Work".into(),
                minutes: 240,
                deadline: Some(app.date),
                ..Default::default()
            },
            body: String::new(),
        })
        .unwrap();
    app.store.save().unwrap();
    send(&mut app, "tA");
    key(&mut app, KeyCode::Enter);
    let path = app.store.events[0].path.clone();
    let raw = app.store.raw(&path).unwrap();
    send(&mut app, "u");
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 0);
    redo(&mut app);
    assert_eq!(app.store.raw(&path).unwrap(), raw);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 240);
    assert!(!path.exists());
    let mut series = app.store.events[0].document.clone();
    series.facts.end = Time(series.facts.start.0 + 60);
    series.facts.rrule = Some("FREQ=DAILY;COUNT=3".into());
    app.store.update_event(&path, series).unwrap();
    app.store.save().unwrap();
    let original = app.store.raw(&path).unwrap();
    send(&mut app, "d");
    let skipped = app.store.raw(&path).unwrap();
    send(&mut app, "u");
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 180);
    assert_eq!(app.occurrences(app.date, app.date).unwrap().len(), 1);
    redo(&mut app);
    assert_eq!(app.store.raw(&path).unwrap(), skipped);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 120);
    assert!(app.occurrences(app.date, app.date).unwrap().is_empty());
    app.store.save().unwrap();
    let saved = Store::open(dir.path().into()).unwrap();
    assert_eq!(saved.allocated(&saved.tasks[0]), 120);
}

#[test]
fn invalid_editor_edits_start_a_new_history_branch() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    send(&mut app, " l u");
    let original = app.store.raw(&path).unwrap();
    assert!(
        app.store
            .editor_finished(&path, original.clone(), Some("invalid".into()))
            .is_err()
    );
    assert!(!app.store.redo().unwrap());
    assert!(app.store.undo().unwrap());
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert!(app.store.redo().unwrap());
    assert_eq!(app.store.raw(&path).unwrap(), "invalid");
    assert!(app.store.save().is_err());
}

#[test]
fn ctrl_r_in_a_form_redoes_text_only_not_calendar_history() {
    let (_dir, mut app) = app();
    event(&mut app);
    send(&mut app, "duaaNew");
    key(&mut app, KeyCode::Esc);
    send(&mut app, "u");
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value.is_empty()));
    redo(&mut app);
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "New"));
    assert_eq!(app.store.events.len(), 1);
    key(&mut app, KeyCode::Esc);
    redo(&mut app);
    assert!(app.store.events.is_empty());
}
