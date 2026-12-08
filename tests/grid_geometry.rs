//! Day rows must be identical, not receive uneven remainder rows on resize.

use callen::{
    app::App,
    config::Config,
    model::{Event, Time},
    storage::{Document, Store},
    ui,
};
use chrono::{Days, NaiveDate};
use ratatui::{
    Terminal,
    backend::TestBackend,
    layout::Rect,
    style::{Color, Modifier},
};

fn sample() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_owned()).unwrap();
    let sunday = NaiveDate::from_ymd_opt(2026, 9, 20).unwrap();
    let mut app = App::new(store, Config::default(), sunday);
    for day in 0..7 {
        app.store
            .create_event(Document {
                facts: Event {
                    title: "BLOCK".into(),
                    date: sunday + Days::new(day),
                    start: Time(480),
                    end: Time(540),
                    color: 2,
                    task: None,
                    rrule: None,
                    repeat_end: None,
                    skips: vec![],
                    overrides: Default::default(),
                    extra: Default::default(),
                },
                body: String::new(),
            })
            .unwrap();
    }
    app.store.save().unwrap();
    (dir, app)
}

#[test]
fn seven_day_rows_and_event_blocks_have_exactly_equal_heights_at_every_size() {
    let (_dir, mut app) = sample();
    for height in 20..=80 {
        let row_height = (height - 6) / 7;
        app.fit_width(100);
        let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        for day in 0..7 {
            let top = 5 + day * row_height;
            let bottom = 4 + (day + 1) * row_height;
            for y in top..=bottom {
                assert_eq!(
                    buffer[(20, y)].bg,
                    Color::Rgb(184, 65, 49),
                    "height {height}, day {day}, row {y}"
                );
            }
            assert!(buffer[(20, bottom)].modifier.contains(Modifier::UNDERLINED));
            assert_eq!(buffer[(20, bottom)].underline_color, Color::Indexed(243));
            let label: String = (20..25)
                .map(|x| buffer[(x, top + (row_height - 1) / 2)].symbol())
                .collect();
            assert_eq!(label, "BLOCK");
        }
        let colored: Vec<_> = (0..height)
            .filter(|y| buffer[(20, *y)].bg != Color::Reset)
            .collect();
        assert_eq!(colored.len(), usize::from(row_height * 7));
    }
}

#[test]
fn cursor_and_event_fills_share_the_same_uniform_day_boundaries() {
    let (_dir, mut app) = sample();
    let sunday = app.first_date;
    for height in [20, 28, 31, 32, 33, 38, 45, 60] {
        let row_height = (height - 6) / 7;
        app.fit_width(100);
        for day in 0..7 {
            app.date = sunday + Days::new(u64::from(day));
            app.time = Time(480);
            let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            let buffer = terminal.backend().buffer();
            let gray_rows: Vec<_> = (0..height)
                .filter(|y| buffer[(19, *y)].bg == Color::Indexed(237))
                .collect();
            assert_eq!(
                gray_rows,
                (5 + day * row_height..=4 + (day + 1) * row_height).collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn spare_rows_are_blank_below_the_grid_and_old_grid_lines_clear_on_resize() {
    let (_dir, mut app) = sample();
    let mut terminal = Terminal::new(TestBackend::new(100, 80)).unwrap();
    for height in [80, 33, 32, 31, 30, 29, 28, 27, 38, 45, 20] {
        app.fit_width(100);
        terminal.backend_mut().resize(100, height);
        terminal.resize(Rect::new(0, 0, 100, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let bottom = 4 + ((height - 6) / 7) * 7;
        let buffer = terminal.backend().buffer();
        for y in bottom + 1..height {
            for x in 11..=97 {
                let cell = &buffer[(x, y)];
                assert_eq!(
                    cell.bg,
                    Color::Reset,
                    "fill below grid at ({x}, {y}), height {height}"
                );
                assert_eq!(
                    cell.symbol(),
                    " ",
                    "rule below grid at ({x}, {y}), height {height}"
                );
                assert!(!cell.modifier.contains(Modifier::UNDERLINED));
            }
        }
    }
}
