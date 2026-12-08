use callen::{
    app::{App, Effect, Mode, Screen},
    config::Config,
    model::{Event, Time},
    storage::{Document, Store},
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    (dir, App::new(store, Config::default(), date))
}

fn event(app: &mut App) -> std::path::PathBuf {
    app.store
        .create_event(Document {
            facts: Event {
                title: "Original".into(),
                date: app.date,
                start: Time(420),
                end: Time(480),
                task: None,
                color: 2,
                rrule: None,
                repeat_end: None,
                skips: vec![],
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: "Keep these notes.\n".into(),
        })
        .unwrap();
    app.store.save().unwrap();
    app.store.clear_history();
    app.store.events[0].path.clone()
}

fn key(app: &mut App, character: char, modifiers: KeyModifiers) -> Effect {
    app.handle(KeyEvent::new(KeyCode::Char(character), modifiers))
        .unwrap()
}

#[test]
fn shifted_lowercase_quit_keys_work_like_uppercase_without_saving_early() {
    for second in ['z', 'q'] {
        let (_dir, mut app) = app();
        let path = event(&mut app);
        let original = std::fs::read_to_string(&path).unwrap();
        let mut changed = app.store.events[0].document.clone();
        changed.facts.title = "Changed".into();
        app.store.update_event(&path, changed).unwrap();
        assert_eq!(key(&mut app, 'z', KeyModifiers::SHIFT), Effect::None);
        assert_eq!(app.quit_prefix(), Some('Z'));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert!(app.store.has_unsaved_changes());
        assert_eq!(key(&mut app, second, KeyModifiers::SHIFT), Effect::Quit);
        assert_eq!(app.store.has_unsaved_changes(), second == 'q');
        assert_eq!(
            std::fs::read_to_string(&path).unwrap() == original,
            second == 'q'
        );
    }
}

#[test]
fn unsupported_control_and_alt_keys_cannot_mutate_records_or_open_modes() {
    for modifiers in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
        for character in ['d', 'a', 'm', 'u', 'z', 'Q', 't', ':'] {
            let (_dir, mut app) = app();
            let path = event(&mut app);
            let original = app.store.raw(&path).unwrap();
            key(&mut app, character, modifiers);
            assert!(
                matches!(app.mode, Mode::Browse),
                "{modifiers:?} {character}"
            );
            assert_eq!(app.screen, Screen::Calendar);
            assert_eq!(app.quit_prefix(), None);
            assert_eq!(app.store.raw(&path).unwrap(), original);
            assert!(!app.store.has_unsaved_changes());
        }
    }
}

#[test]
fn title_search_skips_series_with_no_remaining_occurrences() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    let mut exhausted = app.store.events[0].document.clone();
    exhausted.facts.rrule = Some("FREQ=DAILY;COUNT=1".into());
    exhausted.facts.skips = vec![app.date];
    app.store.update_event(&path, exhausted).unwrap();
    let mut visible = app.store.events[0].document.clone();
    visible.facts.title = "Original visible".into();
    visible.facts.date = app.date.succ_opt().unwrap();
    visible.facts.rrule = None;
    visible.facts.skips.clear();
    app.store.create_event(visible).unwrap();
    key(&mut app, '/', KeyModifiers::NONE);
    for character in "Original".chars() {
        key(&mut app, character, KeyModifiers::NONE);
    }
    app.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.search_query(), Some("Original"));
    let hovered = app.hovered_event().unwrap();
    assert_eq!(app.store.events[hovered].facts().title, "Original visible");
    for character in ['n', 'N', 'n'] {
        key(&mut app, character, KeyModifiers::NONE);
        assert_eq!(app.hovered_event(), Some(hovered));
    }
}

#[test]
fn successive_invalid_editor_changes_can_each_be_undone_then_saved() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    let original = app.store.raw(&path).unwrap();
    let invalid_first = "---\ntitle: [broken\n---\nfirst draft\n".to_owned();
    let invalid_second = "---\ntitle: [still broken\n---\nsecond draft\n".to_owned();
    assert!(
        app.store
            .editor_finished(&path, original.clone(), Some(invalid_first.clone()))
            .is_err()
    );
    assert!(
        app.store
            .editor_finished(&path, invalid_first.clone(), Some(invalid_second))
            .is_err()
    );
    assert_eq!(app.store.events[0].facts().title, "Original");
    assert!(app.store.undo().unwrap());
    assert_eq!(app.store.raw(&path).unwrap(), invalid_first);
    assert!(app.store.save().is_err());
    assert!(app.store.undo().unwrap());
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert!(!app.store.has_unsaved_changes());
    app.store.save().unwrap();
    assert!(!app.store.undo().unwrap());
}

#[test]
fn deleting_an_invalid_editor_draft_remains_fully_undoable() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    let original = app.store.raw(&path).unwrap();
    let invalid = "---\ntitle: [broken\n---\n".to_owned();
    assert!(
        app.store
            .editor_finished(&path, original.clone(), Some(invalid.clone()))
            .is_err()
    );
    app.store.delete(&path).unwrap();
    assert!(app.store.events.is_empty());
    assert!(app.store.undo().unwrap());
    assert_eq!(app.store.raw(&path).unwrap(), invalid);
    assert!(app.store.save().is_err());
    assert!(app.store.undo().unwrap());
    assert_eq!(app.store.events[0].facts().title, "Original");
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn invalid_draft_undo_still_refuses_external_file_conflicts() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    let original = app.store.raw(&path).unwrap();
    let invalid = "---\ntitle: [broken\n---\n".to_owned();
    assert!(
        app.store
            .editor_finished(&path, original.clone(), Some(invalid.clone()))
            .is_err()
    );
    assert!(
        app.store
            .editor_finished(&path, invalid, Some("invalid again".into()))
            .is_err()
    );
    std::fs::write(&path, "changed externally").unwrap();
    assert!(app.store.undo().is_err());
    assert_eq!(app.store.raw(&path).unwrap(), "invalid again");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "changed externally"
    );
    std::fs::write(&path, original).unwrap();
    assert!(app.store.undo().unwrap());
    assert!(app.store.undo().unwrap());
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn undoing_a_repair_does_not_trap_history_at_an_invalid_editor_draft() {
    let (_dir, mut app) = app();
    let path = event(&mut app);
    let original = app.store.raw(&path).unwrap();
    let invalid = "---\ntitle: [broken\n---\n".to_owned();
    assert!(
        app.store
            .editor_finished(&path, original.clone(), Some(invalid.clone()))
            .is_err()
    );
    let repaired = original.replace("Original", "Repaired");
    app.store
        .editor_finished(&path, invalid.clone(), Some(repaired))
        .unwrap();
    assert_eq!(app.store.events[0].facts().title, "Repaired");
    assert!(app.store.undo().unwrap());
    assert_eq!(app.store.raw(&path).unwrap(), invalid);
    assert!(app.store.save().is_err());
    assert!(app.store.undo().unwrap());
    assert_eq!(app.store.events[0].facts().title, "Original");
    assert!(!app.store.has_unsaved_changes());
}
