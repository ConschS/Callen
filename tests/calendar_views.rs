use callen::{
    app::{App, Mode, Screen},
    calendar::{CalendarView, Month},
    config::Config,
    model::{Event, Time},
    storage::{Document, Store},
};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer, style::Color};

fn date(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

fn app(today: &str) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_path_buf()).unwrap();
    let config = Config::default();
    (dir, App::new(store, config, date(today)))
}

fn press(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}

fn key(app: &mut App, character: char) {
    press(app, KeyCode::Char(character));
}

fn add_event(app: &mut App, title: &str, day: &str) {
    app.store
        .create_event(Document {
            facts: Event {
                title: title.into(),
                date: date(day),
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
}

#[test]
fn shifted_week_keys_navigate_and_move_without_changing_time() {
    let (_dir, mut app) = app("2026-12-28");
    let original = app.date;
    key(&mut app, 'J');
    assert_eq!(app.date, original + Days::new(7));
    assert_eq!(app.time, Time(420));
    app.handle(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::SHIFT))
        .unwrap();
    assert_eq!(app.date, original);
    add_event(&mut app, "Move me", "2026-12-28");
    key(&mut app, 'm');
    app.handle(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::SHIFT))
        .unwrap();
    assert!(matches!(app.mode, Mode::Move { date, .. } if date == original + Days::new(7)));
    assert_eq!(app.store.events[0].facts().date, original);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.store.events[0].facts().date, original + Days::new(7));
    key(&mut app, 'u');
    assert_eq!(app.store.events[0].facts().date, original);
    key(&mut app, 'm');
    key(&mut app, 'K');
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.date, original);
}

#[test]
fn shifted_week_keys_do_not_intercept_forms_or_task_rows() {
    let (_dir, mut app) = app("2026-09-21");
    key(&mut app, 'a');
    press(&mut app, KeyCode::Enter);
    key(&mut app, 'J');
    key(&mut app, 'K');
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "JK"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Tab);
    key(&mut app, 'J');
    key(&mut app, 'K');
    assert_eq!(app.screen, Screen::Tasks);
    assert_eq!(app.date, date("2026-09-21"));
}

fn add_colored_event(app: &mut App, title: &str, day: &str, color: u8) {
    add_event(app, title, day);
    let event = app
        .store
        .events
        .iter()
        .find(|event| event.facts().title == title)
        .unwrap();
    let path = event.path.clone();
    let mut document = event.document.clone();
    document.facts.color = color;
    app.store.update_event(&path, document).unwrap();
}

fn draw(app: &mut App, width: u16, height: u16) -> Buffer {
    app.fit_width(width);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| callen::ui::draw(frame, app)).unwrap();
    terminal.backend().buffer().clone()
}

fn text(buffer: &Buffer) -> String {
    buffer.content.iter().map(|cell| cell.symbol()).collect()
}

#[test]
fn month_geometry_covers_four_five_six_weeks_and_leap_years() {
    for (day, weeks, first, last) in [
        ("2026-02-14", 4, "2026-02-01", "2026-02-28"),
        ("2024-02-29", 5, "2024-01-28", "2024-03-02"),
        ("2026-05-31", 6, "2026-04-26", "2026-06-06"),
        ("2026-12-31", 5, "2026-11-29", "2027-01-02"),
    ] {
        let month = Month::containing(date(day));
        assert_eq!(month.weeks, weeks);
        assert_eq!(month.range(), (date(first), date(last)));
        assert_eq!(month.first.day(), 1);
        for cell in 0..weeks * 7 {
            assert_eq!(
                month.date_at(cell),
                Some(date(first) + Days::new(cell.into()))
            );
        }
        assert_eq!(month.date_at(weeks * 7), None);
        assert_eq!(month.range().0.weekday(), Weekday::Sun);
    }
    for day in [NaiveDate::MIN, NaiveDate::MAX] {
        let month = Month::containing(day);
        let (from, to) = month.range();
        assert!((from..=to).contains(&day));
        assert!((4..=6).contains(&month.weeks));
    }
}

#[test]
fn month_navigation_preserves_time_clamps_dates_and_returns_to_week() {
    let (_dir, mut app) = app("2024-01-31");
    app.time = Time(615);
    app.handle(KeyEvent::new(KeyCode::Char('m'), KeyModifiers::SHIFT))
        .unwrap();
    assert_eq!(app.calendar_view, CalendarView::Month);
    key(&mut app, 'M'); // Idempotent, not a toggle.
    assert_eq!(app.calendar_view, CalendarView::Month);
    key(&mut app, ']');
    assert_eq!(app.date, date("2024-02-29"));
    press(&mut app, KeyCode::PageDown);
    assert_eq!(app.date, date("2024-03-29"));
    key(&mut app, '[');
    key(&mut app, 'l');
    assert_eq!(app.date, date("2024-03-01"));
    press(&mut app, KeyCode::Left);
    assert_eq!(app.date, date("2024-02-29"));
    key(&mut app, 'j');
    assert_eq!(app.date, date("2024-03-07"));
    key(&mut app, 'K');
    assert_eq!(app.date, date("2024-02-29"));
    key(&mut app, 'J');
    assert_eq!(app.date, date("2024-03-07"));
    press(&mut app, KeyCode::Up);
    app.handle(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::SHIFT))
        .unwrap();
    assert_eq!(app.date, date("2024-03-07"));
    key(&mut app, 'K');
    assert_eq!(app.date, date("2024-02-29"));
    let revision = app.store.revision();
    for size in [(44, 20), (160, 50), (80, 24)] {
        draw(&mut app, size.0, size.1);
    }
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.calendar_view, CalendarView::Month);
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.calendar_view, CalendarView::Week);
    assert_eq!(app.date, date("2024-02-29"));
    assert_eq!(app.first_date, date("2024-02-25"));
    assert_eq!(app.time, Time(615));
    assert_eq!(app.store.revision(), revision);
    key(&mut app, 'M');
    app.handle(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::SHIFT))
        .unwrap();
    assert_eq!(app.calendar_view, CalendarView::Week);
}

#[test]
fn month_open_day_keys_preserve_cursor_and_do_not_launch_editor() {
    let (_dir, mut app) = app("2026-05-31");
    add_event(&mut app, "Day event", "2026-05-31");
    let path = app.store.events[0].path.clone();
    let revision = app.store.revision();
    for event in [
        KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('O'), KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('o'), KeyModifiers::SHIFT),
    ] {
        key(&mut app, 'M');
        assert_eq!(app.handle(event).unwrap(), callen::app::Effect::None);
        assert_eq!(app.calendar_view, CalendarView::Week);
        assert_eq!(app.date, date("2026-05-31"));
        assert_eq!(app.first_date, date("2026-05-31"));
        assert_eq!(app.time, Time(420));
        assert_eq!(app.store.revision(), revision);
    }
    // The existing week-view editor binding remains unchanged.
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE))
            .unwrap(),
        callen::app::Effect::Edit(path)
    );
    key(&mut app, 'M');
    key(&mut app, 'l'); // Empty days can be opened too.
    key(&mut app, 'O');
    assert_eq!(app.calendar_view, CalendarView::Week);
    assert_eq!(app.date, date("2026-06-01"));
    key(&mut app, 'a');
    press(&mut app, KeyCode::Enter);
    key(&mut app, 'o');
    key(&mut app, 'O');
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "oO"));
}

#[test]
fn month_is_date_selection_not_hidden_event_selection() {
    let (_dir, mut app) = app("2026-05-31");
    add_event(&mut app, "Hidden", "2026-05-31");
    key(&mut app, 'M');
    let revision = app.store.revision();
    assert!(app.hovered_occurrence().is_none());
    for character in ['d', 'm', ' ', 'q', '0', '$', 'n'] {
        assert_eq!(
            app.handle(KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE))
                .unwrap(),
            callen::app::Effect::None
        );
        assert!(matches!(app.mode, Mode::Browse));
        assert_eq!(app.calendar_view, CalendarView::Month);
    }
    assert_eq!(app.store.revision(), revision);
    key(&mut app, 'a');
    assert_eq!(app.calendar_view, CalendarView::Week);
    assert!(matches!(
        app.mode,
        Mode::Place {
            start: Time(420),
            ..
        }
    ));
    press(&mut app, KeyCode::Enter);
    for character in "MJK".chars() {
        key(&mut app, character);
    }
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "MJK"));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.store.events.len(), 2);
    let created = app
        .store
        .events
        .iter()
        .find(|event| event.facts().title == "MJK")
        .unwrap();
    assert_eq!(created.facts().date, date("2026-05-31"));
    key(&mut app, 'M');
    key(&mut app, 'u');
    assert_eq!(app.calendar_view, CalendarView::Month);
    assert_eq!(app.store.events.len(), 1);
}

#[test]
fn month_view_integrates_date_entry_search_tasks_and_modal_input() {
    let (_dir, mut app) = app("2026-05-31");
    add_event(&mut app, "Find me", "2027-01-02");
    press(&mut app, KeyCode::Tab);
    key(&mut app, 'M');
    assert_eq!(app.screen, Screen::Calendar);
    assert_eq!(app.calendar_view, CalendarView::Month);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.calendar_view, CalendarView::Month);
    key(&mut app, 'g');
    for character in "2026-12-31".chars() {
        key(&mut app, character);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.calendar_view, CalendarView::Month);
    assert_eq!(app.date, date("2026-12-31"));
    key(&mut app, 'l');
    assert_eq!(app.date, date("2027-01-01"));
    key(&mut app, '/');
    for character in "find".chars() {
        key(&mut app, character);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.calendar_view, CalendarView::Week);
    assert_eq!(app.date, date("2027-01-02"));
    assert_eq!(app.hovered_event(), Some(0));
    key(&mut app, 'M');
    key(&mut app, '?');
    key(&mut app, 'W');
    assert_eq!(app.calendar_view, CalendarView::Month);
    press(&mut app, KeyCode::Esc);
    key(&mut app, 'T');
    assert_eq!(app.calendar_view, CalendarView::Month);
    assert_eq!(app.date, chrono::Local::now().date_naive());
    key(&mut app, 'g');
    for character in "2027-01-03".chars() {
        key(&mut app, character);
    }
    press(&mut app, KeyCode::Enter);
    key(&mut app, 'b');
    assert_eq!(app.calendar_view, CalendarView::Week);
    key(&mut app, 'm');
    key(&mut app, 'M');
    assert!(matches!(app.mode, Mode::Move { .. }));
    assert_eq!(app.calendar_view, CalendarView::Week);
}

#[test]
fn month_renders_every_date_overflow_and_unicode_without_mutation() {
    let (_dir, mut app) = app("2026-05-31");
    for title in ["First", "Second", "Third", "Fourth", "Fifth"] {
        add_event(&mut app, title, "2026-05-31");
    }
    add_event(&mut app, "界界界界界界界界界界界界界", "2026-05-01");
    add_event(&mut app, "Padding", "2026-06-01");
    key(&mut app, 'M');
    let revision = app.store.revision();
    for (width, height) in [(44, 20), (80, 24), (120, 28), (160, 50)] {
        let buffer = draw(&mut app, width, height);
        let rendered = text(&buffer);
        assert!(rendered.contains("May 2026"));
        assert!(rendered.contains("Sun"));
        assert!(rendered.contains("Sat"));
        assert!(rendered.contains('…'));
        let month = Month::containing(app.date);
        for cell in 0..42 {
            let day = month.date_at(cell).unwrap();
            let x = 2 + (cell % 7) * (width - 3) / 7;
            let y = 4 + (cell / 7) * (height - 5) / 6;
            let label = format!("{}", day.day());
            let actual: String = (0..label.len() as u16)
                .map(|offset| buffer[(x + offset, y)].symbol())
                .collect();
            assert_eq!(actual, label, "{day} at {width}x{height}");
            if day == app.date {
                assert_eq!(buffer[(x, y)].bg, Color::Indexed(237));
            }
        }
        if height == 20 {
            assert!(rendered.contains("+4"));
        }
        if height == 50 {
            assert!(rendered.contains("Fifth"));
        }
        assert_eq!(app.store.revision(), revision);
    }
    assert!(text(&draw(&mut app, 30, 12)).contains("Callen needs"));
}

#[test]
fn month_omits_colors_zero_and_one_from_titles_and_all_counts_at_every_size() {
    let (_visible_dir, mut visible) = app("2026-05-31");
    let (_mixed_dir, mut mixed) = app("2026-05-31");
    for color in (2..10).chain([12, 255]) {
        let title = format!("Event{color}");
        add_colored_event(&mut visible, &title, "2026-05-31", color);
        add_colored_event(&mut mixed, &title, "2026-05-31", color);
    }
    for color in [0, 1, 10, 11, 20, 21] {
        add_colored_event(&mut mixed, &format!("Hidden{color}"), "2026-05-31", color);
        add_colored_event(&mut mixed, &format!("Only{color}"), "2026-05-02", color);
    }
    add_colored_event(&mut mixed, "Classes", "2026-05-01", 0);
    let event = mixed
        .store
        .events
        .iter()
        .find(|event| event.facts().title == "Classes")
        .unwrap();
    let path = event.path.clone();
    let mut document = event.document.clone();
    document.facts.rrule = Some("weekly".into());
    document.facts.repeat_end = Some("6 times".into());
    document.facts.skips.push(date("2026-05-08"));
    document.facts = callen::recurrence::move_event(
        &document.facts,
        date("2026-05-01"),
        date("2026-06-01"),
        Time(600),
    )
    .unwrap();
    mixed.store.update_event(&path, document).unwrap();
    visible.store.save().unwrap();
    mixed.store.save().unwrap();
    let revision = mixed.store.revision();
    let originals: Vec<_> = mixed
        .store
        .events
        .iter()
        .map(|event| (event.path.clone(), mixed.store.raw(&event.path).unwrap()))
        .collect();
    key(&mut visible, 'M');
    key(&mut mixed, 'M');
    for (width, height) in [(44, 20), (80, 24), (120, 28), (160, 50), (240, 80)] {
        assert_eq!(
            draw(&mut mixed, width, height),
            draw(&mut visible, width, height),
            "hidden colors changed month at {width}x{height}"
        );
    }
    let (from, to) = Month::containing(mixed.date).range();
    assert!(
        mixed.occurrences(from, to).unwrap().len() > visible.occurrences(from, to).unwrap().len()
    );
    assert_eq!(mixed.store.revision(), revision);
    assert!(!mixed.store.has_unsaved_changes());
    for (path, raw) in originals {
        assert_eq!(mixed.store.raw(&path).unwrap(), raw);
    }
}

#[test]
fn month_filter_does_not_hide_week_blocks_search_or_task_allocation() {
    let (_dir, mut app) = app("2026-05-31");
    app.store
        .create_task(Document {
            facts: callen::model::Task {
                title: "Study".into(),
                deadline: Some(app.date),
                minutes: 300,
                ..Default::default()
            },
            body: String::new(),
        })
        .unwrap();
    for (title, color, start, recurring) in [
        ("Class", 0, 420, true),
        ("Work", 1, 540, false),
        ("Exam", 2, 660, true),
    ] {
        add_colored_event(&mut app, title, "2026-05-31", color);
        let event = app
            .store
            .events
            .iter()
            .find(|event| event.facts().title == title)
            .unwrap();
        let path = event.path.clone();
        let mut document = event.document.clone();
        document.facts.start = Time(start);
        document.facts.end = Time(start + 60);
        if color < 2 {
            document.facts.task = Some(app.store.tasks[0].link());
        }
        if recurring {
            document.facts.rrule = Some("weekly".into());
            document.facts.repeat_end = Some("3 times".into());
        }
        app.store.update_event(&path, document).unwrap();
    }
    app.store.save().unwrap();
    let revision = app.store.revision();
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 240);
    key(&mut app, 'M');
    let month = text(&draw(&mut app, 160, 50));
    assert!(!month.contains("Class") && !month.contains("Work"));
    assert!(
        month.contains("Exam"),
        "other recurring colors stay visible"
    );
    press(&mut app, KeyCode::Enter);
    let week = text(&draw(&mut app, 160, 50));
    assert!(week.contains("Class") && week.contains("Work"));
    key(&mut app, 'M');
    for ch in "/Class".chars() {
        key(&mut app, ch);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.calendar_view, CalendarView::Week);
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].facts().title,
        "Class"
    );
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 240);
    assert_eq!(
        app.store.tasks[0]
            .facts()
            .unblocked(app.store.allocated(&app.store.tasks[0])),
        60
    );
    assert_eq!(app.store.revision(), revision);
}

#[test]
fn month_color_filter_refreshes_after_edits_undo_redo_and_external_reload() {
    let (_dir, mut app) = app("2026-05-31");
    add_colored_event(&mut app, "Class", "2026-05-31", 0);
    app.store.save().unwrap();
    key(&mut app, 'M');
    assert!(!text(&draw(&mut app, 160, 50)).contains("Class"));
    let path = app.store.events[0].path.clone();
    let mut document = app.store.events[0].document.clone();
    document.facts.color = 2;
    app.store.update_event(&path, document).unwrap();
    assert!(text(&draw(&mut app, 160, 50)).contains("Class"));
    key(&mut app, 'u');
    assert!(!text(&draw(&mut app, 160, 50)).contains("Class"));
    app.handle(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL))
        .unwrap();
    assert!(text(&draw(&mut app, 160, 50)).contains("Class"));
    app.store.save().unwrap();
    let raw = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, raw.replace("color: 2", "color: 1")).unwrap();
    key(&mut app, 'r');
    assert!(!text(&draw(&mut app, 160, 50)).contains("Class"));
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn month_uses_recurring_wall_clock_events_and_refreshes_after_edits_undo_reload() {
    let (_dir, mut app) = app("2026-05-01");
    add_event(&mut app, "Night", "2026-05-01");
    let path = app.store.events[0].path.clone();
    let mut document = app.store.events[0].document.clone();
    document.facts.start = Time(19 * 60 + 30);
    document.facts.end = Time(20 * 60 + 30);
    document.facts.rrule = Some("FREQ=DAILY;COUNT=2".into());
    document.facts.skips.push(date("2026-05-02"));
    app.store.update_event(&path, document).unwrap();
    app.store.save().unwrap();
    key(&mut app, 'M');
    let rendered = text(&draw(&mut app, 160, 50));
    assert_eq!(rendered.matches("Night").count(), 1);
    let (from, to) = Month::containing(app.date).range();
    let occurrences = app.occurrences(from, to).unwrap();
    assert_eq!(occurrences.len(), 1);
    assert_eq!(occurrences[0].occurrence.date, date("2026-05-01"));
    assert_eq!(occurrences[0].occurrence.start, Time(19 * 60 + 30));
    let mut document = app.store.events[0].document.clone();
    document.facts = callen::recurrence::move_event(
        &document.facts,
        date("2026-05-01"),
        date("2026-06-01"),
        Time(600),
    )
    .unwrap();
    app.store.update_event(&path, document).unwrap();
    // June 1 is padding in May's six-week grid. The exception must appear even
    // outside its original repeat range, using the same occurrence machinery.
    let occurrences = app.occurrences(from, to).unwrap();
    assert_eq!(occurrences.len(), 1);
    assert_eq!(occurrences[0].occurrence.date, date("2026-06-01"));
    assert_eq!(text(&draw(&mut app, 160, 50)).matches("Night").count(), 1);
    key(&mut app, 'u');
    assert_eq!(text(&draw(&mut app, 160, 50)).matches("Night").count(), 1);
    app.store.save().unwrap();
    let raw = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, raw.replace("Night", "Reloaded")).unwrap();
    key(&mut app, 'r');
    assert_eq!(
        text(&draw(&mut app, 160, 50)).matches("Reloaded").count(),
        1
    );
    assert_eq!(app.calendar_view, CalendarView::Month);
}

#[test]
fn month_navigation_stops_at_supported_date_limits() {
    for (limit, back) in [(NaiveDate::MIN, true), (NaiveDate::MAX, false)] {
        let day = if back {
            limit + Days::new(7)
        } else {
            limit - Days::new(7)
        };
        let (_dir, mut app) = app(&day.to_string());
        key(&mut app, 'M');
        for _ in 0..40 {
            key(&mut app, if back { '[' } else { ']' });
            key(&mut app, if back { 'K' } else { 'J' });
            key(&mut app, if back { 'h' } else { 'l' });
        }
        assert_eq!(app.first_date.weekday(), Weekday::Sun);
        assert!(app.first_date.checked_add_days(Days::new(6)).is_some());
        draw(&mut app, 44, 20);
    }
}
