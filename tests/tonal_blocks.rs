use callen::{
    app::{App, Mode},
    config::Config,
    model::{Event, Time},
    storage::{Document, Store},
    ui,
};
use chrono::NaiveDate;
use ratatui::{
    Terminal,
    backend::TestBackend,
    layout::Rect,
    style::{Color, Modifier},
};

fn sample(color: u8, start: u16, end: u16) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_owned()).unwrap();
    let monday = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let mut app = App::new(store, Config::default(), monday);
    add(&mut app, "Tonal title", color, start, end);
    app.date = app.first_date;
    app.fit_width(100);
    (dir, app)
}

fn add(app: &mut App, title: &str, color: u8, start: u16, end: u16) {
    app.store
        .create_event(Document {
            facts: Event {
                title: title.into(),
                date: NaiveDate::from_ymd_opt(2026, 9, 21).unwrap(),
                start: Time(start),
                end: Time(end),
                color,
                task: None,
                rrule: None,
                repeat_end: None,
                skips: vec![],
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: "Keep my notes.\n".into(),
        })
        .unwrap();
}

fn draw(app: &App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let clock = app.first_date.and_hms_opt(12, 0, 0).unwrap();
    terminal
        .draw(|frame| ui::draw_at(frame, app, clock))
        .unwrap();
    terminal.backend().buffer().clone()
}

#[test]
fn all_ten_colors_have_vertical_cuts_constant_down_each_column() {
    let colors = [
        (157u8, 96u8, 54u8),
        (105, 80, 59),
        (178, 59, 43),
        (163, 90, 73),
        (33, 26, 20),
        (164, 77, 34),
        (67, 56, 44),
        (135, 49, 40),
        (128, 96, 39),
        (107, 57, 44),
    ];
    for (index, (r, g, b)) in colors.into_iter().enumerate() {
        let (_dir, app) = sample(index as u8, 420, 480);
        let buffer = draw(&app, 100, 41);
        let rect = Rect::new(11, 10, 8, 5);
        for x in rect.x..rect.right() {
            let delta =
                [6, 3, 0, -3, -6][usize::from(x - rect.x) * 4 / usize::from(rect.width - 1)];
            let expected = Color::Rgb(
                r.saturating_add_signed(delta),
                g.saturating_add_signed(delta),
                b.saturating_add_signed(delta),
            );
            for y in rect.y..rect.bottom() {
                let cell = &buffer[(x, y)];
                assert_eq!(cell.bg, expected, "at ({x}, {y})");
                assert!(!cell.modifier.contains(Modifier::REVERSED));
            }
        }
        assert_eq!(app.store.events[0].facts().color, index as u8);
    }
}

#[test]
fn partial_edges_use_the_column_tone_and_one_or_two_column_events_stay_flat() {
    let (_dir, app) = sample(2, 545, 605);
    let buffer = draw(&app, 100, 20);
    for y in 7..=8 {
        assert_eq!(buffer[(27, y)].symbol(), "▐");
        assert_eq!(buffer[(27, y)].fg, Color::Rgb(184, 65, 49));
        assert_eq!(buffer[(27, y)].bg, Color::Reset);
        assert_eq!(buffer[(35, y)].symbol(), "▌");
        assert_eq!(buffer[(35, y)].fg, Color::Rgb(172, 53, 37));
        assert_eq!(buffer[(36, y)].bg, Color::Reset);
    }
    let (_dir, app) = sample(2, 420, 435);
    let buffer = draw(&app, 100, 41);
    for y in 10..15 {
        for x in 11..13 {
            assert_eq!(buffer[(x, y)].bg, Color::Rgb(178, 59, 43));
        }
    }
}

#[test]
fn events_never_paint_outside_the_grid_even_before_a_resize_is_refitted() {
    for (width, height) in [(44, 20), (45, 21), (80, 24), (100, 41), (136, 38)] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let date = NaiveDate::from_ymd_opt(2026, 9, 20).unwrap();
        let mut app = App::new(store, Config::default(), date);
        // Intentionally stale fitting reproduces a resize in flight.
        app.fit_width(160);
        app.time = Time(1305);
        let before = draw(&app, width, height);
        for (start, end, title) in [
            (415, 430, "界界👩‍💻 clipped start"),
            (480, 590, "Long wrapped event title"),
            (640, 646, "tiny at right edge"),
            (1260, 1380, "Long clipped evening event"),
            (1319, 1320, "!"),
        ] {
            add(&mut app, title, 2, start, end);
        }
        app.store.save().unwrap();
        let after = draw(&app, width, height);
        let grid = Rect::new(11, 5, ((width - 13) / 2) * 2, height - 6);
        for y in 0..height {
            for x in 0..width {
                if !grid.contains((x, y).into()) {
                    assert_eq!(
                        after[(x, y)],
                        before[(x, y)],
                        "{width}x{height}: event escaped grid at ({x}, {y})"
                    );
                }
            }
        }
    }
}

#[test]
fn offscreen_placement_and_cursor_are_clipped_to_the_current_grid_after_resize() {
    let (_dir, mut app) = sample(0, 420, 480);
    app.fit_width(160);
    app.date = app.first_date;
    app.time = Time(1305);
    app.mode = Mode::Place {
        start: Time(1305),
        end: Time(1320),
    };
    let buffer = draw(&app, 44, 20);
    // No Sunday evening preview or cell cursor belongs in this morning window.
    assert!(
        !buffer
            .content
            .iter()
            .any(|cell| cell.bg == Color::Indexed(237))
    );
}

#[test]
fn tonal_redraws_are_identical_and_never_touch_stored_facts_or_notes() {
    let (_dir, app) = sample(0, 422, 497);
    let path = app.store.events[0].path.clone();
    let original = app.store.raw(&path).unwrap();
    let revision = app.store.revision();
    let first = draw(&app, 100, 41);
    for _ in 0..10 {
        assert_eq!(draw(&app, 100, 41), first);
    }
    assert_eq!(app.store.revision(), revision);
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert!(!path.exists(), "rendering must not save a pending event");
}
