//! New events grow to either side of their initial cell before being committed.
use callen::{
    app::{App, Mode},
    calendar::CalendarView,
    config::Config,
    model::{Event, Task, Time},
    storage::{Document, Store},
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    (
        dir,
        App::new(
            store,
            Config::default(),
            NaiveDate::from_ymd_opt(2026, 10, 12).unwrap(),
        ),
    )
}
fn key(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}
fn send(app: &mut App, text: &str) {
    for ch in text.chars() {
        key(app, KeyCode::Char(ch));
    }
}
fn span(app: &App) -> (Time, Time) {
    let Mode::Place { start, end } = app.mode else {
        panic!("expected new-event preview")
    };
    (start, end)
}

#[test]
fn reversing_direction_shrinks_to_the_anchor_then_grows_on_the_other_side() {
    let (_dir, mut app) = app();
    send(&mut app, "a");
    for (movement, start, end, cursor) in [
        ('h', 405, 435, 405),
        ('h', 390, 435, 390),
        ('l', 405, 435, 405),
        ('l', 420, 435, 420),
        ('l', 420, 450, 435),
        ('l', 420, 465, 450),
        ('h', 420, 450, 435),
        ('h', 420, 435, 420),
        ('h', 405, 435, 405),
    ] {
        key(&mut app, KeyCode::Char(movement));
        assert_eq!(span(&app), (Time(start), Time(end)));
        assert_eq!(app.time, Time(cursor));
        assert!(app.store.events.is_empty());
        assert!(!app.store.has_unsaved_changes());
    }
    key(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.time, Time(405));
    assert!(
        !app.store.undo().unwrap(),
        "preview must not add undo entries"
    );
}

#[test]
fn arrows_uppercase_and_shifted_lowercase_work_like_h_and_l() {
    for (left, right) in [
        (
            KeyEvent::new(KeyCode::Left, KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Right, KeyModifiers::NONE),
        ),
        (
            KeyEvent::new(KeyCode::Char('H'), KeyModifiers::NONE),
            KeyEvent::new(KeyCode::Char('L'), KeyModifiers::NONE),
        ),
        (
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::Char('l'), KeyModifiers::SHIFT),
        ),
    ] {
        let (_dir, mut app) = app();
        send(&mut app, "a");
        app.handle(left).unwrap();
        assert_eq!(span(&app), (Time(405), Time(435)));
        app.handle(right).unwrap();
        assert_eq!(span(&app), (Time(420), Time(435)));
        app.handle(right).unwrap();
        assert_eq!(span(&app), (Time(420), Time(450)));
    }
}

#[test]
fn building_backwards_from_a_later_appointment_saves_the_chosen_span_and_undoes_once() {
    for confirm in [KeyCode::Char('a'), KeyCode::Enter] {
        let (dir, mut app) = app();
        app.store
            .create_event(Document {
                facts: Event {
                    title: "Meeting".into(),
                    date: app.date,
                    start: Time(540),
                    end: Time(600),
                    color: 7,
                    task: None,
                    rrule: None,
                    repeat_end: None,
                    skips: vec![],
                    overrides: Default::default(),
                    extra: Default::default(),
                },
                body: "\nKeep this appointment.\n".into(),
            })
            .unwrap();
        app.store.save().unwrap();
        app.store.clear_history();
        let meeting = app.store.events[0].path.clone();
        let original = std::fs::read(&meeting).unwrap();
        app.time = Time(525); // The last free cell immediately before the meeting.
        send(&mut app, "ahhh");
        assert_eq!(span(&app), (Time(480), Time(540)));
        assert!(!app.store.has_unsaved_changes());
        key(&mut app, confirm);
        assert!(
            matches!(&app.mode, Mode::Form(form) if form.fields[2].value == "8am" && form.fields[3].value == "60m")
        );
        assert_eq!(app.time, Time(480));
        send(&mut app, "Prep");
        key(&mut app, KeyCode::Enter);
        let prep = app
            .store
            .events
            .iter()
            .find(|event| event.facts().title == "Prep")
            .unwrap();
        assert_eq!(
            (prep.facts().start, prep.facts().end),
            (Time(480), Time(540))
        );
        assert_eq!(prep.facts().color, 2);
        assert!(!prep.path.exists());
        assert_eq!(std::fs::read(&meeting).unwrap(), original);
        app.store.save().unwrap();
        assert_eq!(Store::open(dir.path().into()).unwrap().events.len(), 2);
        send(&mut app, "u");
        assert_eq!(app.store.events.len(), 1);
        assert_eq!(app.store.raw(&meeting).unwrap().as_bytes(), original);
        assert!(app.store.redo().unwrap());
        assert_eq!(app.store.events.len(), 2);
    }
}

#[test]
fn sizing_clamps_at_day_edges_for_every_slot_size_and_pans_with_the_active_edge() {
    for step in [15, 30, 60] {
        let (_dir, mut app) = app();
        app.config.slot_minutes = step;
        app.fit_width(44);
        send(&mut app, "a");
        for _ in 0..200 {
            send(&mut app, "h");
        }
        assert_eq!(span(&app), (Time(0), Time(420 + step)));
        assert_eq!(app.time, Time(0));
        assert_eq!(app.view_start, 0);
        for _ in 0..200 {
            send(&mut app, "l");
        }
        assert_eq!(span(&app), (Time(420), Time(1440)));
        assert_eq!(app.time, Time(1440 - step));
        assert!(app.view_start <= app.time.0);
        assert!(app.time.0 < app.view_start + app.visible_slots * step);
        key(&mut app, KeyCode::Esc);
        assert!(!app.store.has_unsaved_changes());
        app.time = Time(1439);
        send(&mut app, "al");
        assert_eq!(span(&app), (Time(1440 - step), Time(1440)));
        send(&mut app, "h");
        assert_eq!(span(&app), (Time(1440 - 2 * step), Time(1440)));
        assert!(!app.store.has_unsaved_changes());
    }
}

#[test]
fn off_grid_sizing_can_return_to_the_exact_anchor_after_hitting_midnight() {
    let (_dir, mut app) = app();
    app.time = Time(422);
    send(&mut app, "a");
    for _ in 0..100 {
        send(&mut app, "h");
    }
    assert_eq!(span(&app), (Time(0), Time(437)));
    for _ in 0..29 {
        send(&mut app, "l");
    }
    assert_eq!(span(&app), (Time(422), Time(437)));
    assert_eq!(app.time, Time(422));
    send(&mut app, "lhh");
    assert_eq!(span(&app), (Time(407), Time(437)));
}

#[test]
fn backwards_sizing_of_a_carried_task_keeps_its_link_and_allocation() {
    let (dir, mut app) = app();
    app.store
        .create_task(Document {
            facts: Task {
                title: "Work".into(),
                deadline: Some(app.date),
                minutes: 60,
                ..Default::default()
            },
            body: String::new(),
        })
        .unwrap();
    app.store.save().unwrap();
    send(&mut app, "tAo");
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Esc);
    assert!(app.carried_task.is_some());
    send(&mut app, "ah");
    assert_eq!(span(&app), (Time(405), Time(435)));
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 0);
    key(&mut app, KeyCode::Enter);
    key(&mut app, KeyCode::Enter);
    assert_eq!(
        app.store.events[0].facts().task.as_deref(),
        Some("../tasks/Work.md")
    );
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 30);
    assert!(app.carried_task.is_none());
    app.store.save().unwrap();
    let saved = Store::open(dir.path().into()).unwrap();
    assert_eq!(saved.allocated(&saved.tasks[0]), 30);
    send(&mut app, "u");
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 0);
    assert!(app.store.redo().unwrap());
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 30);
}

#[test]
fn month_creation_opens_week_and_sizes_backwards_without_changing_date() {
    let (_dir, mut app) = app();
    let date = app.date;
    send(&mut app, "Mah");
    assert_eq!(app.calendar_view, CalendarView::Week);
    assert_eq!(app.date, date);
    assert_eq!(span(&app), (Time(405), Time(435)));
    key(&mut app, KeyCode::Enter);
    send(&mut app, "Early");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.store.events[0].facts().date, date);
    assert_eq!(app.store.events[0].facts().start, Time(405));
}
