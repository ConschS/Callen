use callen::{
    app::{App, Mode},
    calendar::{CalendarView, overlapping_spans},
    config::Config,
    model::{Event, Time},
    storage::{Document, Store},
    ui,
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    style::{Color, Modifier},
};

const CONFLICT: Color = Color::Rgb(255, 255, 255);

fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_owned()).unwrap();
    let date = "2026-09-21".parse().unwrap();
    (dir, App::new(store, Config::default(), date))
}

fn add(app: &mut App, title: &str, start: u16, end: u16) {
    app.store
        .create_event(Document {
            facts: Event {
                title: title.into(),
                date: app.date,
                start: Time(start),
                end: Time(end),
                color: 2,
                task: None,
                rrule: None,
                repeat_end: None,
                skips: vec![],
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: "Keep **notes**.\n".into(),
        })
        .unwrap();
}

fn press(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}

fn draw(app: &mut App, width: u16, height: u16) -> Buffer {
    app.fit_width(width);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let clock = NaiveDate::from_ymd_opt(2026, 9, 21)
        .unwrap()
        .and_hms_opt(6, 0, 0)
        .unwrap();
    terminal
        .draw(|frame| ui::draw_at(frame, app, clock))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn row(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect()
}

fn conflict_columns(buffer: &Buffer, y: u16) -> Vec<u16> {
    (0..buffer.area.width)
        .filter(|&x| buffer[(x, y)].bg == CONFLICT)
        .collect()
}

#[test]
#[allow(clippy::single_range_in_vec_init)] // Expected values are spans, not minute lists.
fn exact_overlap_geometry_handles_nesting_chains_ties_and_adjacency() {
    assert_eq!(overlapping_spans([420..540, 450..510]), vec![450..510]);
    assert_eq!(
        overlapping_spans([420..540, 450..510, 480..600]),
        vec![450..540]
    );
    assert_eq!(overlapping_spans([420..450, 450..480]), vec![]);
    assert_eq!(
        overlapping_spans([420..480, 420..480, 435..450]),
        vec![420..480]
    );
    assert_eq!(
        overlapping_spans([420..480, 430..440, 450..460]),
        vec![430..440, 450..460]
    );
    assert_eq!(
        overlapping_spans([420..450, 430..440, 440..450]),
        vec![430..450]
    );
    assert!(overlapping_spans([420..420]).is_empty());
}

#[test]
fn conflicts_are_visible_without_hover_and_preserve_grid_fills_and_day_height() {
    let (_dir, mut app) = app();
    add(&mut app, "Research", 420, 540);
    add(&mut app, "Call", 450, 510);
    app.time = Time(600); // Neither event is hovered.
    let revision = app.store.revision();
    for (width, height) in [(44, 20), (100, 28), (136, 45)] {
        let buffer = draw(&mut app, width, height);
        let day_height = (height - 6) / 7;
        let bottom = 4 + 2 * day_height;
        let label_y = 5 + day_height + (day_height - 1) / 2;
        assert_eq!(buffer[(8, label_y)].symbol(), " ");
        for y in 5 + day_height..=bottom {
            assert_eq!(conflict_columns(&buffer, y), (15..23).collect::<Vec<_>>());
        }
        for x in 11..27 {
            assert!(buffer[(x, bottom)].modifier.contains(Modifier::UNDERLINED));
            assert_eq!(buffer[(x, bottom)].underline_color, Color::Indexed(243));
            assert_ne!(buffer[(x, bottom)].bg, Color::Reset);
            assert_eq!(buffer[(x, bottom + 1)].bg, Color::Reset);
        }
        for x in [11, 15, 23, 27] {
            assert_eq!(buffer[(x, bottom)].symbol(), "▏");
            assert_eq!(
                buffer[(x, bottom)].fg,
                if x == 11 || x == 27 {
                    Color::Indexed(244)
                } else {
                    Color::Indexed(238)
                }
            );
        }
    }
    assert_eq!(app.store.revision(), revision);
}

#[test]
fn covered_titles_reflow_into_one_fragment_without_overwriting_other_blocks_or_edges() {
    let (_dir, mut app) = app();
    add(&mut app, "ABCDEFGHI", 420, 540);
    add(&mut app, "Call", 450, 510);
    app.time = Time(600);
    let buffer = draw(&mut app, 100, 28);
    for (y, expected) in [(8, "ABC"), (9, "DEF"), (10, "GHI")] {
        let text: String = (24..27).map(|x| buffer[(x, y)].symbol()).collect();
        assert_eq!(text, expected);
        assert!((12..15).all(|x| buffer[(x, y)].symbol() == " "));
        assert_eq!(buffer[(23, y)].symbol(), "▏");
    }
    let text: String = (16..20).map(|x| buffer[(x, 9)].symbol()).collect();
    assert_eq!(text, "Call");
}

#[test]
fn identical_events_have_a_count_and_each_can_be_cycled_and_deleted_undoably() {
    let (dir, mut app) = app();
    add(&mut app, "Alpha", 420, 480);
    add(&mut app, "Beta", 420, 480);
    app.store.save().unwrap();
    app.time = Time(420);
    let first = app.hovered_occurrence().unwrap();
    let buffer = draw(&mut app, 100, 28);
    assert!(row(&buffer, 27).contains("Overlap 1/2"));
    assert!(row(&buffer, 27).contains("7am–8am"));
    assert!(row(&buffer, 27).contains(&app.store.events[first.event_index].facts().title));
    press(&mut app, KeyCode::Char('c'));
    let second = app.hovered_occurrence().unwrap();
    assert_ne!(first, second);
    assert!(row(&draw(&mut app, 100, 28), 27).contains("Overlap 2/2"));
    assert!(
        !app.store.has_unsaved_changes(),
        "inspection is not a mutation"
    );
    let deleted = app.store.events[second.event_index].path.clone();
    let original = app.store.raw(&deleted).unwrap();
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.store.events.len(), 1);
    assert!(deleted.exists(), "deletion remains pending");
    assert!(!row(&draw(&mut app, 100, 28), 27).contains("Overlap"));
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.store.raw(&deleted).unwrap(), original);
    assert!(!app.store.has_unsaved_changes());
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.hovered_occurrence(), Some(second));
    press(&mut app, KeyCode::Char('m'));
    press(&mut app, KeyCode::Char('l'));
    press(&mut app, KeyCode::Enter);
    app.store.save().unwrap();
    let reopened = Store::open(dir.path().to_owned()).unwrap();
    assert_eq!(
        reopened
            .events
            .iter()
            .find(|e| e.path == deleted)
            .unwrap()
            .facts()
            .start,
        Time(435)
    );
    assert_eq!(
        reopened
            .events
            .iter()
            .find(|e| e.path == deleted)
            .unwrap()
            .document
            .body,
        "Keep **notes**.\n"
    );
}

#[test]
fn cycling_works_during_search_without_replacing_search_navigation() {
    let (_dir, mut app) = app();
    add(&mut app, "Find Alpha", 420, 480);
    add(&mut app, "Find Beta", 420, 480);
    press(&mut app, KeyCode::Char('/'));
    for ch in "Find".chars() {
        press(&mut app, KeyCode::Char(ch));
    }
    press(&mut app, KeyCode::Enter);
    let first = app.hovered_occurrence().unwrap();
    press(&mut app, KeyCode::Char('c'));
    assert_ne!(app.hovered_occurrence(), Some(first.clone()));
    assert_eq!(app.search_query(), Some("Find"));
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(app.hovered_occurrence(), Some(first));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.search_query(), Some("Find"));
}

#[test]
fn adjacent_minute_events_in_one_cell_are_not_reported_as_conflicts() {
    let (_dir, mut app) = app();
    add(&mut app, "Early", 421, 425);
    add(&mut app, "Later", 425, 429);
    app.time = Time(420);
    let buffer = draw(&mut app, 100, 28);
    assert!(row(&buffer, 27).contains("Cell 1/2"));
    assert!(conflict_columns(&buffer, 10).is_empty());
    assert_ne!(buffer[(8, 9)].symbol(), "!");
    press(&mut app, KeyCode::Char('c'));
    assert!(row(&draw(&mut app, 100, 28), 27).contains("Cell 2/2"));
}

#[test]
fn minute_conflicts_clip_and_remain_visible_at_minimum_size_and_coarser_grids() {
    for step in [15, 30, 60] {
        let (_dir, mut app) = app();
        app.config.slot_minutes = step;
        add(&mut app, "Alpha", 421, 424);
        add(&mut app, "Beta", 423, 425);
        app.time = Time(420);
        let buffer = draw(&mut app, 44, 20);
        for y in 7..=8 {
            assert_eq!(conflict_columns(&buffer, y), vec![11, 12]);
            // Fractional edges must not retain a colored sliver over the white.
            for x in [11, 12] {
                if matches!(buffer[(x, y)].symbol(), "▌" | "▐") {
                    assert_eq!(buffer[(x, y)].fg, CONFLICT);
                }
            }
        }
        assert!(row(&buffer, 19).contains("Overlap 1/2"));
        assert!(row(&buffer, 19).contains("7:01am–7:04am"));
    }
}

#[test]
fn previews_warn_about_conflicts_without_counting_the_moved_event_twice() {
    let (_dir, mut app) = app();
    add(&mut app, "Alpha", 420, 480);
    add(&mut app, "Beta", 480, 540);
    app.store.save().unwrap();
    app.time = Time(420);
    press(&mut app, KeyCode::Char('m'));
    assert!(conflict_columns(&draw(&mut app, 100, 28), 10).is_empty());
    press(&mut app, KeyCode::Char('l'));
    assert_eq!(conflict_columns(&draw(&mut app, 100, 28), 10), vec![19, 20]);
    press(&mut app, KeyCode::Esc);
    assert!(conflict_columns(&draw(&mut app, 100, 28), 10).is_empty());
    app.mode = Mode::Place {
        start: Time(450),
        end: Time(465),
    };
    assert_eq!(conflict_columns(&draw(&mut app, 100, 28), 10), vec![15, 16]);
    press(&mut app, KeyCode::Esc);
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn recurring_occurrences_and_exceptions_have_distinct_conflict_candidates() {
    let (_dir, mut app) = app();
    add(&mut app, "Daily", 420, 480);
    let mut document = app.store.events[0].document.clone();
    document.facts.rrule = Some("FREQ=DAILY;COUNT=3".into());
    document.facts.overrides.insert(
        app.date.succ_opt().unwrap(),
        callen::model::EventOverride {
            date: app.date,
            start: Time(435),
            end: Time(465),
        },
    );
    let path = app.store.events[0].path.clone();
    app.store.update_event(&path, document).unwrap();
    app.time = Time(435);
    let candidates = app.cell_occurrences();
    assert_eq!(candidates.len(), 2);
    assert_ne!(
        candidates[0].occurrence.source_date,
        candidates[1].occurrence.source_date
    );
    let buffer = draw(&mut app, 100, 28);
    assert_eq!(conflict_columns(&buffer, 10), (13..17).collect::<Vec<_>>());
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(app.hovered_occurrence(), Some(candidates[1].clone()));
    press(&mut app, KeyCode::Char('d'));
    assert_eq!(app.cell_occurrences().len(), 1);
    assert!(conflict_columns(&draw(&mut app, 100, 28), 10).is_empty());
    press(&mut app, KeyCode::Char('u'));
    assert_eq!(app.cell_occurrences().len(), 2);
}

#[test]
fn white_cells_survive_hover_and_cycling_while_titles_stay_readable() {
    let (_dir, mut app) = app();
    add(&mut app, "Alpha", 420, 480);
    add(&mut app, "Beta", 420, 480);
    app.time = Time(420);
    let revision = app.store.revision();
    for _ in 0..3 {
        let title = app.store.events[app.hovered_event().unwrap()]
            .facts()
            .title
            .clone();
        let buffer = draw(&mut app, 100, 28);
        for y in 8..=10 {
            assert_eq!(conflict_columns(&buffer, y), (11..19).collect::<Vec<_>>());
        }
        assert!(row(&buffer, 9).contains(&title));
        for x in 12..12 + title.len() as u16 {
            assert_eq!(buffer[(x, 9)].fg, Color::Rgb(0, 0, 0));
        }
        press(&mut app, KeyCode::Char('c'));
    }
    assert_eq!(app.store.revision(), revision);
}

#[test]
fn now_underlines_white_cells_without_erasing_the_conflict_fill() {
    let (_dir, mut app) = app();
    add(&mut app, "Alpha", 420, 480);
    add(&mut app, "Beta", 420, 480);
    app.time = Time(420);
    app.fit_width(100);
    let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
    let now = app.date.and_hms_opt(7, 0, 0).unwrap();
    terminal
        .draw(|frame| ui::draw_at(frame, &app, now))
        .unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(conflict_columns(buffer, 10), (11..19).collect::<Vec<_>>());
    assert_eq!(buffer[(11, 10)].underline_color, Color::Indexed(109));
    assert_eq!(buffer[(12, 10)].underline_color, Color::Indexed(109));
    assert_eq!(buffer[(13, 10)].underline_color, Color::Indexed(243));
}

#[test]
fn partial_overlap_whitens_whole_cells_but_not_touching_or_neighboring_cells() {
    let (_dir, mut app) = app();
    add(&mut app, "Alpha", 420, 480);
    add(&mut app, "Beta", 449, 451);
    app.time = Time(420);
    let buffer = draw(&mut app, 100, 28);
    // A two-minute overlap crosses 7:30, so both containing slots turn white.
    for y in 8..=10 {
        assert_eq!(conflict_columns(&buffer, y), (13..17).collect::<Vec<_>>());
        assert_ne!(buffer[(12, y)].bg, CONFLICT);
        assert_ne!(buffer[(17, y)].bg, CONFLICT);
    }
}

#[test]
fn month_keeps_date_selection_and_does_not_cycle_hidden_events() {
    let (_dir, mut app) = app();
    add(&mut app, "Alpha", 420, 480);
    add(&mut app, "Beta", 420, 480);
    app.calendar_view = CalendarView::Month;
    press(&mut app, KeyCode::Char('c'));
    assert!(app.hovered_occurrence().is_none());
    assert!(app.cell_occurrences().is_empty());
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.hovered_occurrence(),
        app.cell_occurrences().first().cloned()
    );
}
