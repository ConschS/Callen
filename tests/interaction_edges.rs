use callen::{
    app::{App, Boundary, Mode},
    config::Config,
    model::{Event, Task, Time},
    storage::{Document, Store},
    ui,
};
use chrono::{Days, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

fn date(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

fn app(today: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_path_buf()).unwrap();
    let config = Config::default();
    (dir, App::new(store, config, date(today)))
}

fn add(app: &mut App, title: &str, day: &str, start: u16, end: u16, recurring: bool) {
    app.store
        .create_event(Document {
            facts: Event {
                title: title.into(),
                date: date(day),
                start: Time(start),
                end: Time(end),
                color: 2,
                task: None,
                rrule: recurring.then(|| "FREQ=DAILY;COUNT=3".into()),
                repeat_end: None,
                skips: vec![],
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: "Keep my notes.\n".into(),
        })
        .unwrap();
    app.store.save().unwrap();
    app.store.clear_history();
}

fn press(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
    assert!(
        app.message.is_none(),
        "ordinary boundaries must not open a modal notice"
    );
}

fn key(app: &mut App, character: char) {
    press(app, KeyCode::Char(character));
}

fn draw(app: &mut App, width: u16) -> String {
    app.fit_width(width);
    let mut terminal = Terminal::new(TestBackend::new(width, 28)).unwrap();
    terminal.draw(|frame| ui::draw(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn recurring_moves_stop_before_invalid_midnight_previews() {
    for selected_day in ["2026-09-21", "2026-09-22"] {
        let selected_time = 1380;
        let (_dir, mut app) = app(selected_day);
        add(&mut app, "Late block", "2026-09-21", 1380, 1440, true);
        app.time = Time(selected_time);
        key(&mut app, 'm');
        let revision = app.store.revision();
        for _ in 0..12 {
            key(&mut app, 'l');
            assert_eq!(
                (app.date, app.time),
                (date(selected_day), Time(selected_time))
            );
            let preview = app
                .move_preview(app.date, app.date + Days::new(1))
                .unwrap()
                .unwrap();
            assert_eq!(preview.occurrences[0].start, Time(selected_time));
            assert_eq!(app.store.revision(), revision);
            assert!(!app.store.has_unsaved_changes());
            draw(&mut app, 44);
        }
        key(&mut app, 'h'); // No dismissal or hidden excess steps to unwind.
        assert_eq!(app.time, Time(selected_time - 15));
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Browse));
        let span = app.store.events[0].facts().span(date(selected_day));
        assert_eq!((span.start, span.end), (Time(1365), Time(1425)));
        key(&mut app, 'u');
        assert!(!app.store.has_unsaved_changes());
        assert!(!app.store.undo().unwrap());
    }
}

#[test]
fn carried_task_block_cannot_disappear_during_a_move_past_midnight() {
    let (_dir, mut app) = app("2026-09-21");
    app.store
        .create_task(Document {
            facts: Task {
                title: "Deadline".into(),
                deadline: Some(app.date),
                minutes: 120,
                ..Default::default()
            },
            body: "Task notes.\n".into(),
        })
        .unwrap();
    add(&mut app, "Deadline", "2026-09-21", 1380, 1440, false);
    let path = app.store.events[0].path.clone();
    let mut document = app.store.events[0].document.clone();
    document.facts.task = Some(app.store.tasks[0].link());
    app.store.update_event(&path, document).unwrap();
    app.store.save().unwrap();
    app.store.clear_history();
    app.time = Time(1380);
    key(&mut app, 'm');
    for _ in 0..10 {
        key(&mut app, 'l');
        assert_eq!(app.time, Time(1380));
        assert_eq!(
            app.move_preview(app.date, app.date)
                .unwrap()
                .unwrap()
                .occurrences
                .len(),
            1
        );
    }
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);
    key(&mut app, 'j');
    key(&mut app, 'h');
    key(&mut app, 'm');
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.store.events[0].facts().date, date("2026-09-22"));
    assert_eq!(app.store.events[0].facts().start, Time(1365));
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);
    key(&mut app, 'u');
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn moving_across_a_clock_change_keeps_the_written_time() {
    let (_dir, mut app) = app("2026-03-07");
    add(&mut app, "Early", "2026-03-07", 150, 210, true);
    app.time = Time(150);
    key(&mut app, 'm');
    key(&mut app, 'j');
    assert_eq!((app.date, app.time), (date("2026-03-08"), Time(150)));
    let preview = app.move_preview(app.date, app.date).unwrap().unwrap();
    assert_eq!(preview.occurrences[0].start, Time(150));
    assert!(!app.store.has_unsaved_changes());
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.store.events[0].facts().span(date("2026-03-07")).date,
        date("2026-03-08")
    );
}

#[test]
fn off_grid_move_panning_and_resizing_never_shift_the_time_grid() {
    for step in [15, 30, 60] {
        let (_dir, mut app) = app("2026-09-21");
        app.config.slot_minutes = step;
        app.fit_width(44);
        add(&mut app, "Exact minutes", "2026-09-21", 422, 487, false);
        app.time = Time(420);
        key(&mut app, 'm');
        for _ in 0..8 {
            key(&mut app, 'h');
        }
        for _ in 0..80 {
            key(&mut app, 'l');
            for width in [44, 100, 140] {
                draw(&mut app, width);
                assert!(
                    app.view_start.is_multiple_of(step),
                    "viewport {} must stay on {step}-minute boundaries",
                    app.view_start
                );
                assert!(app.time.0 >= app.view_start);
                assert!(app.time.0 < app.view_start + app.visible_slots * step);
            }
        }
        assert_eq!(app.time, Time(1375));
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            (
                app.store.events[0].facts().start,
                app.store.events[0].facts().end
            ),
            (Time(1375), Time(1440))
        );
    }
}

#[test]
fn cancelling_a_move_restores_the_selected_overlap_not_just_the_cursor() {
    let (_dir, mut app) = app("2026-09-21");
    add(&mut app, "First", "2026-09-21", 420, 480, false);
    add(&mut app, "Second", "2026-09-21", 420, 480, false);
    key(&mut app, 'n');
    let hovered = app.hovered_occurrence().unwrap();
    assert_eq!(
        app.store.events[hovered.event_index].facts().title,
        "Second"
    );
    key(&mut app, 'm');
    key(&mut app, 'j');
    key(&mut app, 'l');
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.date, app.time), (date("2026-09-21"), Time(420)));
    assert_eq!(app.hovered_occurrence(), Some(hovered));
    key(&mut app, 'd');
    assert_eq!(app.store.events[0].facts().title, "First");
}

#[test]
fn stretching_stops_at_midnight_and_minimum_duration_without_modal_errors() {
    for boundary in [Boundary::Start, Boundary::End] {
        let (_dir, mut app) = app("2026-09-21");
        let (start, end, time, outward, inward) = match boundary {
            Boundary::Start => (0, 60, 0, 'h', 'l'),
            Boundary::End => (1380, 1440, 1425, 'l', 'h'),
        };
        add(&mut app, "Edge", "2026-09-21", start, end, false);
        app.time = Time(time);
        key(&mut app, ' ');
        assert!(matches!(app.mode, Mode::Stretch { boundary: actual, .. } if actual == boundary));
        let revision = app.store.revision();
        for _ in 0..3 {
            key(&mut app, outward);
        }
        assert_eq!(app.store.revision(), revision);
        for _ in 0..4 {
            key(&mut app, inward);
        }
        assert_eq!(app.store.events[0].facts().duration(), 15);
        let revision = app.store.revision();
        for _ in 0..3 {
            key(&mut app, inward);
        }
        assert_eq!(app.store.revision(), revision);
        key(&mut app, 'u');
        assert_eq!(app.store.events[0].facts().duration(), 30);
        key(&mut app, outward);
        assert_eq!(app.store.events[0].facts().duration(), 45);
        press(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Browse));
    }
}
