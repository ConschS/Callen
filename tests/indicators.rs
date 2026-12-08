use callen::{
    app::{App, Mode, Screen},
    calendar::CalendarView,
    config::Config,
    model::{Event, Time},
    storage::{Document, Store},
    ui,
};
use chrono::{NaiveDate, NaiveDateTime};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Color};

const NOW_COLOR: Color = Color::Indexed(109);

fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_path_buf()).unwrap();
    let config = Config::default();
    let day: NaiveDate = "2026-09-21".parse().unwrap();
    (dir, App::new(store, config, day))
}

fn instant(value: &str) -> NaiveDateTime {
    // Fixtures describe local wall-clock readings, not instants to convert.
    NaiveDateTime::parse_from_str(value.trim_end_matches('Z'), "%Y-%m-%dT%H:%M:%S").unwrap()
}

fn draw(app: &mut App, now: &str, width: u16, height: u16) -> Buffer {
    app.fit_width(width);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| ui::draw_at(frame, app, instant(now)))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn press(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}

fn add_event(app: &mut App) {
    app.store
        .create_event(Document {
            facts: Event {
                title: "Preserve this title".into(),
                date: app.date,
                start: Time(542),
                end: Time(605),
                color: 2,
                task: None,
                rrule: None,
                repeat_end: None,
                skips: vec![],
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: "Notes stay unchanged.\n".into(),
        })
        .unwrap();
}

fn markers(buffer: &Buffer) -> Vec<(u16, u16)> {
    let mut result = vec![];
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            if buffer[(x, y)].symbol() == "▾" && buffer[(x, y)].fg == NOW_COLOR {
                result.push((x, y));
            }
        }
    }
    result
}

#[test]
fn now_floors_to_quarter_hours_and_advances_without_cursor_changes() {
    let (_dir, mut app) = app();
    let cursor = (app.date, app.time, app.first_date);
    let revision = app.store.revision();
    for (clock, column) in [
        ("2026-09-21T09:00:00Z", 8),
        ("2026-09-21T09:07:30Z", 8),
        ("2026-09-21T09:14:59Z", 8),
        ("2026-09-21T09:15:00Z", 9),
        ("2026-09-21T09:29:59Z", 9),
        ("2026-09-21T09:30:00Z", 10),
    ] {
        let buffer = draw(&mut app, clock, 120, 28);
        let x = 11 + column * 2;
        assert_eq!(markers(&buffer), [(x, 2)]);
        let bottom = 4 + 2 * (28 - 6) / 7; // Monday's bottom rule.
        assert_eq!(buffer[(x, bottom)].underline_color, NOW_COLOR);
        assert_eq!(buffer[(x + 1, bottom)].underline_color, NOW_COLOR);
        assert_eq!(buffer[(x + 2, bottom)].underline_color, Color::Indexed(243));
        assert_eq!((app.date, app.time, app.first_date), cursor);
        assert_eq!(app.store.revision(), revision);
        assert!(!app.store.has_unsaved_changes());
    }
}

#[test]
fn now_uses_local_wall_clock_and_tracks_midnight() {
    let (_dir, mut app) = app();
    let buffer = draw(&mut app, "2026-09-21T17:14:59Z", 160, 28);
    assert_eq!(markers(&buffer), [(91, 2)]);
    assert_eq!(buffer[(91, 10)].underline_color, NOW_COLOR);
    app.config.start_hour = 0;
    app.config.end_hour = 24;
    app.view_start = 0;
    let before = draw(&mut app, "2026-09-21T23:59:59Z", 220, 28);
    assert_eq!(markers(&before), [(201, 2)]);
    let after = draw(&mut app, "2026-09-22T00:00:00Z", 220, 28);
    assert_eq!(markers(&after), [(11, 2)]);
    assert_eq!(after[(11, 13)].underline_color, NOW_COLOR);
}

#[test]
fn now_clips_to_visible_week_and_time_and_handles_coarser_grids() {
    let (_dir, mut app) = app();
    for clock in [
        "2026-09-28T09:15:00Z",
        "2026-09-21T06:59:59Z",
        "2026-09-21T22:00:00Z",
    ] {
        assert!(markers(&draw(&mut app, clock, 160, 28)).is_empty());
    }
    assert!(markers(&draw(&mut app, "2026-09-21T12:15:00Z", 44, 20)).is_empty());
    // Panning, not the clock, controls what is visible.
    app.time = Time(735);
    assert_eq!(
        markers(&draw(&mut app, "2026-09-21T12:15:00Z", 44, 20)),
        [(39, 2)]
    );
    for step in [30, 60] {
        app.config.slot_minutes = step;
        app.view_start = 420;
        let buffer = draw(&mut app, "2026-09-21T09:29:59Z", 160, 28);
        assert_eq!(markers(&buffer), [(11 + (555 - 420) / step * 2, 2)]);
    }
    app.calendar_view = CalendarView::Month;
    assert!(markers(&draw(&mut app, "2026-09-21T09:15:00Z", 120, 28)).is_empty());
    app.screen = Screen::Tasks;
    assert!(markers(&draw(&mut app, "2026-09-21T09:15:00Z", 120, 28)).is_empty());
}

#[test]
fn now_preserves_titles_partial_edges_cursor_fills_and_rule_foregrounds() {
    let (_dir, mut app) = app();
    add_event(&mut app);
    app.time = Time(555);
    for (width, height) in [(44, 20), (100, 28), (140, 45)] {
        let baseline = draw(&mut app, "2026-09-28T09:15:00Z", width, height);
        let marked = draw(&mut app, "2026-09-21T09:15:00Z", width, height);
        let (marker_x, marker_y) = markers(&marked)[0];
        let bottom = 4 + 2 * ((height - 6) / 7);
        for y in 0..height {
            for x in 0..width {
                if (x, y) == (marker_x, marker_y) {
                    continue;
                }
                let before = &baseline[(x, y)];
                let after = &marked[(x, y)];
                assert_eq!(before.symbol(), after.symbol());
                assert_eq!(before.bg, after.bg);
                assert_eq!(before.fg, after.fg);
                assert_eq!(before.modifier, after.modifier);
                if y != bottom || !(marker_x..marker_x + 2).contains(&x) {
                    assert_eq!(before.underline_color, after.underline_color);
                }
            }
        }
    }
    assert_eq!(app.store.events[0].facts().start, Time(542));
    assert_eq!(app.store.events[0].facts().end, Time(605));
}

#[test]
fn unsaved_dot_is_one_subtle_margin_cell_on_every_screen() {
    let (_dir, mut app) = app();
    for (screen, view) in [
        (Screen::Calendar, CalendarView::Week),
        (Screen::Calendar, CalendarView::Month),
        (Screen::Tasks, CalendarView::Week),
    ] {
        app.screen = screen;
        app.calendar_view = view;
        let clean = draw(&mut app, "2026-09-21T09:15:00Z", 100, 28);
        assert!(!app.store.has_unsaved_changes());
        app.store.set_editor("vim").unwrap();
        let dirty = draw(&mut app, "2026-09-21T09:15:00Z", 100, 28);
        let changes: Vec<_> = clean
            .content
            .iter()
            .zip(&dirty.content)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(changes, [199]);
        assert_eq!(dirty[(99, 1)].symbol(), "•");
        assert_eq!(dirty[(99, 1)].fg, Color::Indexed(244));
        assert_eq!(dirty[(99, 1)].bg, Color::Reset);
        app.store.undo().unwrap();
        assert_eq!(draw(&mut app, "2026-09-21T09:15:00Z", 100, 28), clean);
    }
}

#[test]
fn unsaved_state_tracks_pending_differences_not_undo_history_or_drafts() {
    let (_dir, mut app) = app();
    press(&mut app, KeyCode::Char('a'));
    assert!(!app.store.has_unsaved_changes());
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('X'));
    assert!(matches!(app.mode, Mode::Form(_)));
    assert!(!app.store.has_unsaved_changes());
    press(&mut app, KeyCode::Esc);
    add_event(&mut app);
    assert!(app.store.has_unsaved_changes());
    let path = app.store.events[0].path.clone();
    app.store.delete(&path).unwrap();
    assert!(!app.store.has_unsaved_changes()); // Create then delete cancels out.
    app.store.undo().unwrap();
    assert!(app.store.has_unsaved_changes());
    app.store.save().unwrap();
    assert!(!app.store.has_unsaved_changes()); // Undo history still exists.
    app.store.undo().unwrap();
    assert!(app.store.has_unsaved_changes()); // Undo after save is a pending delete.
    app.store.save().unwrap();
    assert!(!app.store.has_unsaved_changes());
    app.store.set_show_completed(true).unwrap();
    app.store.reload().unwrap();
    assert!(app.store.has_unsaved_changes()); // Reload preserves pending settings.
    app.store.save().unwrap();
    assert_eq!(
        draw(&mut app, "2026-09-21T09:15:00Z", 100, 28)[(99, 1)].symbol(),
        " "
    );
}

#[test]
fn invalid_editor_and_failed_save_keep_the_unsaved_indicator() {
    let (_dir, mut app) = app();
    add_event(&mut app);
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let raw = app.store.raw(&path).unwrap();
    assert!(
        app.store
            .editor_finished(&path, raw.clone(), Some("not an event".into()))
            .is_err()
    );
    assert!(app.store.has_unsaved_changes());
    assert!(app.store.save().is_err());
    assert_eq!(
        draw(&mut app, "2026-09-21T09:15:00Z", 100, 28)[(99, 1)].symbol(),
        "•"
    );
    app.store.undo().unwrap();
    assert!(!app.store.has_unsaved_changes());
    app.store.delete(&path).unwrap();
    std::fs::write(&path, raw.replace("Notes", "External notes")).unwrap();
    assert!(app.store.save().is_err());
    assert!(app.store.has_unsaved_changes());
    assert_eq!(
        draw(&mut app, "2026-09-21T09:15:00Z", 100, 28)[(99, 1)].symbol(),
        "•"
    );
}
