use std::fs;

use callen::{
    app::{App, Boundary, Effect, Mode, Screen},
    config::Config,
    form::Form,
    model::{Event, Task, Time},
    storage::{Document, Store},
    ui,
};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 9, 21).unwrap()
}

fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_path_buf()).unwrap();
    (dir, App::new(store, Config::default(), date()))
}

fn press(app: &mut App, key: KeyCode) {
    app.handle(KeyEvent::new(key, KeyModifiers::NONE)).unwrap();
}

fn character(app: &mut App, key: char) {
    press(app, KeyCode::Char(key));
}

fn event(title: &str, start: u16, end: u16) -> Document<Event> {
    Document {
        facts: Event {
            title: title.into(),
            date: date(),
            start: Time(start),
            end: Time(end),
            task: None,
            color: 2,
            rrule: None,
            repeat_end: None,
            skips: Vec::new(),
            overrides: Default::default(),
            extra: Default::default(),
        },
        body: "\nKeep **my notes**.\n\n".into(),
    }
}

// Independent rendering expectation: base colors and indices are unchanged;
// sufficiently wide blocks receive vertical cuts with a subtle tonal wash.
fn event_column_color(
    color: ratatui::style::Color,
    x: u16,
    left: u16,
    right: u16,
) -> ratatui::style::Color {
    use ratatui::style::Color;
    if right - left < 3 || !(left..right).contains(&x) {
        return color;
    }
    let delta = [6, 3, 0, -3, -6][usize::from(x - left) * 4 / usize::from(right - left - 1)];
    match color {
        Color::Rgb(r, g, b) => Color::Rgb(
            r.saturating_add_signed(delta),
            g.saturating_add_signed(delta),
            b.saturating_add_signed(delta),
        ),
        other => other,
    }
}

fn add_task(app: &mut App) {
    app.store
        .create_task(Document {
            facts: Task {
                title: "Write proposal".into(),
                deadline: Some(date()),
                minutes: 120,
                extra: Default::default(),
                ..Default::default()
            },
            body: String::new(),
        })
        .unwrap();
}

#[test]
fn carry_allocate_shorten_delete_and_undo() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    press(&mut app, KeyCode::Tab);
    character(&mut app, 'A');
    assert_eq!(app.screen, Screen::Calendar);
    assert!(app.carried_task.is_some());
    character(&mut app, ' '); // Resize the carried two-hour block to one hour.
    for _ in 0..4 {
        character(&mut app, 'h');
    }
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.carried_task.is_none());
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);
    character(&mut app, 'l');
    character(&mut app, 'l'); // Right half of the 07:00–08:00 event.
    character(&mut app, ' ');
    assert!(matches!(
        app.mode,
        Mode::Stretch {
            boundary: Boundary::End,
            ..
        }
    ));
    character(&mut app, 'h');
    assert_eq!(
        app.store.tasks[0]
            .facts()
            .unblocked(app.store.allocated(&app.store.tasks[0])),
        75
    );
    press(&mut app, KeyCode::Esc);
    character(&mut app, 'd');
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 0);
    character(&mut app, 'u');
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 45);
    character(&mut app, 'u');
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);
}

#[test]
fn each_stretch_is_one_undo_and_escape_keeps_changes() {
    let (_dir, mut app) = app();
    app.store
        .create_event(event("Deep work", 420, 540))
        .unwrap();
    character(&mut app, ' ');
    character(&mut app, 'h');
    character(&mut app, 'h');
    assert_eq!(app.store.events[0].facts().start, Time(390));
    press(&mut app, KeyCode::Esc);
    character(&mut app, 'u');
    assert_eq!(app.store.events[0].facts().start, Time(405));
    character(&mut app, 'u');
    assert_eq!(app.store.events[0].facts().start, Time(420));
}

#[test]
fn stretch_uses_exact_cell_and_event_midpoints_for_every_slot_size() {
    for (step, start, end, boundary) in [
        (15, 420, 435, Boundary::End),
        (15, 420, 436, Boundary::Start),
        (30, 420, 450, Boundary::End),
        (30, 420, 451, Boundary::Start),
        (60, 420, 480, Boundary::End),
        (60, 420, 481, Boundary::Start),
    ] {
        let (_dir, mut app) = app();
        app.config.slot_minutes = step;
        app.store.create_event(event("Work", start, end)).unwrap();
        character(&mut app, ' ');
        assert!(matches!(app.mode, Mode::Stretch { boundary: actual, .. } if actual == boundary));
    }
}

#[test]
fn overlapping_and_partial_cell_events_are_reachable() {
    let (_dir, mut app) = app();
    app.store.create_event(event("First", 420, 480)).unwrap();
    app.store.create_event(event("Second", 425, 430)).unwrap();
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].facts().title,
        "First"
    );
    character(&mut app, 'n');
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].facts().title,
        "Second"
    );
    character(&mut app, 'd');
    assert_eq!(app.store.events.len(), 1);
    assert_eq!(app.store.events[0].facts().title, "First");
}

#[test]
fn event_jumps_visit_overlaps_and_other_weeks_in_both_directions() {
    let (_dir, mut app) = app();
    character(&mut app, 'w');
    character(&mut app, 'b');
    assert_eq!((app.date, app.time), (date(), Time(420)));
    for title in ["First", "Same start"] {
        app.store.create_event(event(title, 425, 480)).unwrap();
    }
    app.store.create_event(event("Overlap", 430, 450)).unwrap();
    let mut later = event("Another week", 1420, 1440);
    later.facts.date = later.facts.date + Days::new(20);
    app.store.create_event(later).unwrap();
    let expected: Vec<_> = app.store.events.iter().map(|e| e.path.clone()).collect();
    app.time = Time(0);
    app.fit_width(44);
    for path in &expected {
        character(&mut app, 'w');
        assert_eq!(&app.store.events[app.hovered_event().unwrap()].path, path);
        assert_eq!(app.first_date.weekday(), Weekday::Sun);
        assert!(app.time.0 >= app.view_start);
        assert!(app.time.0 < app.view_start + app.visible_slots * app.config.slot_minutes);
    }
    let last = (app.date, app.time);
    character(&mut app, 'w');
    assert_eq!((app.date, app.time), last);
    for path in expected.iter().rev().skip(1) {
        character(&mut app, 'b');
        assert_eq!(&app.store.events[app.hovered_event().unwrap()].path, path);
    }
    character(&mut app, 'b');
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].path,
        expected[0]
    );
    app.date = date() + Days::new(1);
    character(&mut app, 'b');
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].path,
        expected[2]
    );
    app.date = date() + Days::new(1);
    character(&mut app, 'w');
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].path,
        expected[3]
    );
}

#[test]
fn e_visits_block_ends_across_dates_preserving_exact_times_and_files() {
    for step in [15, 30, 60] {
        let (_dir, mut app) = app();
        app.config.slot_minutes = step;
        app.fit_width(44);
        app.store.create_event(event("First", 422, 497)).unwrap();
        app.store.create_event(event("Tiny", 498, 501)).unwrap();
        let mut later = event("Midnight", 1439, 1440);
        later.facts.date = later.facts.date + Days::new(8);
        app.store.create_event(later).unwrap();
        app.store.save().unwrap();
        app.store.clear_history();
        let revision = app.store.revision();
        let saved: Vec<_> = app
            .store
            .events
            .iter()
            .map(|record| (record.path.clone(), fs::read(&record.path).unwrap()))
            .collect();
        app.time = Time(360); // Empty space before the first block.
        for (title, day, end) in [
            ("First", date(), 497),
            ("Tiny", date(), 501),
            ("Midnight", date() + Days::new(8), 1440),
        ] {
            character(&mut app, 'e');
            assert_eq!((app.date, app.time), (day, Time((end - 1) / step * step)));
            assert_eq!(
                app.store.events[app.hovered_event().unwrap()].facts().title,
                title
            );
            assert_eq!(app.first_date.weekday(), Weekday::Sun);
            assert!(app.time.0 >= app.view_start);
            assert!(app.time.0 < app.view_start + app.visible_slots * step);
        }
        character(&mut app, 'e'); // No event after the last block.
        assert_eq!(
            (app.date, app.time),
            (date() + Days::new(8), Time(1440 - step))
        );
        assert_eq!(app.store.revision(), revision);
        for (path, bytes) in saved {
            assert_eq!(app.store.raw(&path).unwrap().as_bytes(), bytes);
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }
}

#[test]
fn b_from_an_event_end_visits_its_start_before_the_previous_event() {
    for step in [15, 30, 60] {
        let (_dir, mut app) = app();
        app.config.slot_minutes = step;
        app.fit_width(44);
        app.store.create_event(event("Event 1", 420, 480)).unwrap();
        app.store.create_event(event("Event 2", 482, 617)).unwrap();
        app.store.save().unwrap();
        let revision = app.store.revision();
        character(&mut app, 'w');
        character(&mut app, 'e');
        assert_eq!(
            app.store.events[app.hovered_event().unwrap()].facts().title,
            "Event 2"
        );
        character(&mut app, 'b');
        assert_eq!(app.time, Time(482 / step * step));
        assert_eq!(
            app.store.events[app.hovered_event().unwrap()].facts().title,
            "Event 2"
        );
        assert!(app.time.0 >= app.view_start);
        assert!(app.time.0 < app.view_start + app.visible_slots * step);
        character(&mut app, 'b');
        assert_eq!(app.time, Time(420));
        assert_eq!(
            app.store.events[app.hovered_event().unwrap()].facts().title,
            "Event 1"
        );
        character(&mut app, 'b');
        assert_eq!(app.time, Time(420));
        app.time = Time(482); // Exact off-grid start is already in the first cell.
        character(&mut app, 'b');
        assert_eq!(app.time, Time(420));
        app.time = Time(660); // Empty space goes to the previous block's start.
        character(&mut app, 'b');
        assert_eq!(app.time, Time(482 / step * step));
        assert_eq!(app.store.revision(), revision);
        assert_eq!(app.store.events[1].facts().start, Time(482));
        assert_eq!(app.store.events[1].facts().end, Time(617));
    }
}

#[test]
fn b_keeps_the_hovered_overlap_selected_for_start_stretching() {
    let (_dir, mut app) = app();
    app.store.create_event(event("Outer", 420, 600)).unwrap();
    app.store.create_event(event("Inner", 435, 497)).unwrap();
    app.time = Time(450);
    character(&mut app, 'n');
    character(&mut app, 'e');
    character(&mut app, 'b');
    assert_eq!(app.time, Time(435));
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].facts().title,
        "Inner"
    );
    character(&mut app, ' ');
    assert!(matches!(
        app.mode,
        Mode::Stretch {
            boundary: Boundary::Start,
            ..
        }
    ));
    character(&mut app, 'h');
    assert_eq!(app.store.events[1].facts().start, Time(420));
    assert_eq!(app.store.events[0].facts().start, Time(420));
}

#[test]
fn e_keeps_the_hovered_overlap_selected_and_space_stretches_its_end() {
    let (_dir, mut app) = app();
    app.store.create_event(event("Outer", 420, 600)).unwrap();
    app.store.create_event(event("Inner", 435, 497)).unwrap();
    app.time = Time(450);
    character(&mut app, 'n');
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].facts().title,
        "Inner"
    );
    character(&mut app, 'e');
    assert_eq!(app.time, Time(495));
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].facts().title,
        "Inner"
    );
    character(&mut app, ' ');
    assert!(matches!(
        app.mode,
        Mode::Stretch {
            boundary: Boundary::End,
            ..
        }
    ));
    character(&mut app, 'l');
    assert_eq!(app.store.events[1].facts().end, Time(512));
    assert_eq!(app.store.events[0].facts().end, Time(600));
}

#[test]
fn e_is_safe_without_events_and_remains_literal_in_forms() {
    let (_dir, mut app) = app();
    character(&mut app, 'e');
    assert_eq!((app.date, app.time), (date(), Time(420)));
    character(&mut app, 't');
    character(&mut app, 'e');
    assert_eq!(app.task_index, 0);
    character(&mut app, 'a');
    character(&mut app, 'e');
    let Mode::Form(form) = &app.mode else {
        panic!("Expected task form")
    };
    assert_eq!(form.fields[0].value, "e");
}

#[test]
fn day_boundary_jumps_pan_and_reset_overlaps_without_changing_records() {
    for step in [15, 30, 60] {
        let (_dir, mut app) = app();
        app.config.slot_minutes = step;
        for title in ["All day", "Overlap"] {
            app.store.create_event(event(title, 0, 1440)).unwrap();
        }
        app.store.save().unwrap();
        let revision = app.store.revision();
        let original_day = app.date;
        for (width, height) in [(44, 20), (140, 45)] {
            app.fit_width(width);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            for (key, time) in [('$', 1440 - step), ('0', 0)] {
                character(&mut app, 'n');
                assert_eq!(app.hovered_event(), Some(1));
                character(&mut app, key);
                assert_eq!((app.date, app.time), (original_day, Time(time)));
                assert_eq!(app.hovered_event(), Some(0));
                assert!(app.time.0 >= app.view_start);
                assert!(app.time.0 < app.view_start + app.visible_slots * step);
                terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
                character(&mut app, key); // Repeated jumps stay at the boundary.
                assert_eq!(app.time, Time(time));
            }
        }
        assert_eq!(app.store.revision(), revision);
        assert_eq!(app.first_date.weekday(), Weekday::Sun);
    }
}

#[test]
fn task_boundary_jumps_scroll_and_cancel_or_reset_the_g_prefix() {
    let (_dir, mut app) = app();
    for index in 0..12 {
        app.store
            .create_task(Document {
                facts: Task {
                    title: format!("Task {index:02}"),
                    deadline: Some(date() + Days::new(index)),
                    minutes: 60,
                    extra: Default::default(),
                    ..Default::default()
                },
                body: String::new(),
            })
            .unwrap();
    }
    let revision = app.store.revision();
    character(&mut app, 't');
    for (width, height) in [(44, 20), (140, 45)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        character(&mut app, 'G');
        assert_eq!(app.task_index, 11);
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(text.contains("Task 11") && text.contains("1–12 of 12"));
        character(&mut app, 'g');
        assert_eq!(app.task_index, 11);
        assert!(app.task_jump_pending() && matches!(app.mode, Mode::Browse));
        character(&mut app, 'g');
        assert_eq!(app.task_index, 0);
        assert!(!app.task_jump_pending());
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(text.contains("Task 00") && text.contains("1–12 of 12"));
    }
    character(&mut app, 'G');
    character(&mut app, 'g');
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.task_index, 11);
    assert!(!app.task_jump_pending());
    character(&mut app, 'g');
    character(&mut app, 'k');
    assert_eq!(app.task_index, 10);
    assert!(!app.task_jump_pending());
    character(&mut app, 'g');
    character(&mut app, 'G');
    assert_eq!(app.task_index, 11);
    assert!(!app.task_jump_pending());
    character(&mut app, 'g');
    character(&mut app, 't');
    assert_eq!(app.screen, Screen::Calendar);
    character(&mut app, 'g');
    assert!(
        matches!(&app.mode, Mode::Form(form) if matches!(form.kind, callen::form::Kind::GoToDate))
    );
    assert_eq!(app.store.revision(), revision);
}

#[test]
fn boundary_bindings_handle_empty_tasks_and_remain_literal_in_forms() {
    let (_dir, mut app) = app();
    character(&mut app, 't');
    for key in "Ggg0$".chars() {
        character(&mut app, key);
    }
    assert_eq!(app.task_index, 0);
    assert_eq!(app.time, Time(420));
    assert!(matches!(app.mode, Mode::Browse));
    character(&mut app, 'g');
    character(&mut app, 'a');
    for key in "0$ggG".chars() {
        character(&mut app, key);
    }
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "0$ggG"));
    assert!(!app.task_jump_pending());
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    character(&mut app, 't');
    character(&mut app, 'G');
    assert!(matches!(app.mode, Mode::Browse));
    character(&mut app, 'a');
    character(&mut app, 'a');
    for key in "0$ggG".chars() {
        character(&mut app, key);
    }
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "0$ggG"));
}

#[test]
fn new_event_uses_its_title_and_keeps_its_filename_and_task_link_when_edited() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    let mut document = event("Write proposal", 422, 497);
    document.facts.task = Some(app.store.tasks[0].link());
    app.store.create_event(document).unwrap();
    let path = app.store.events[0].path.clone();
    assert_eq!(path.file_name().unwrap(), "Write proposal.md");
    assert!(!path.exists());
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 75);
    app.store.save().unwrap();
    let original = fs::read_to_string(&path).unwrap();
    let mut changed = app.store.events[0].document.clone();
    changed.facts.title = "Updated proposal".into();
    app.store.update_event(&path, changed).unwrap();
    app.store.save().unwrap();
    assert_eq!(app.store.events[0].path, path);
    assert_eq!(
        app.store.events[0].facts().task,
        Some(app.store.tasks[0].link())
    );
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 75);
    assert!(!path.with_file_name("Updated proposal.md").exists());
    app.store.undo().unwrap();
    assert_eq!(app.store.raw(&path).unwrap(), original);
    app.store.save().unwrap();
    let reopened = Store::open(app.store.root.clone()).unwrap();
    assert_eq!(reopened.events[0].path, path);
    assert_eq!(reopened.events[0].facts().title, "Write proposal");
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn title_filenames_reserve_saved_pending_and_deleted_names_and_never_clobber() {
    let (_dir, mut app) = app();
    let folder = app.store.root.join("events");
    let first = folder.join("Meeting.md");
    fs::write(&first, event("Existing", 420, 480).encode().unwrap()).unwrap();
    app.store.create_event(event("meeting", 480, 540)).unwrap();
    app.store.create_event(event("Meeting", 540, 600)).unwrap();
    assert!(
        app.store
            .events
            .iter()
            .any(|record| record.path == folder.join("meeting (2).md"))
    );
    assert!(
        app.store
            .events
            .iter()
            .any(|record| record.path == folder.join("Meeting (3).md"))
    );
    app.store.delete(&first).unwrap();
    app.store.create_event(event("Meeting", 600, 660)).unwrap();
    let fourth = folder.join("Meeting (4).md");
    assert!(app.store.events.iter().any(|record| record.path == fourth));
    app.store.undo().unwrap();
    app.store.undo().unwrap();
    assert!(app.store.events.iter().any(|record| record.path == first));
    app.store.save().unwrap();
    let reopened = Store::open(app.store.root.clone()).unwrap();
    assert_eq!(reopened.events.len(), 3);
    app.store.create_event(event("Meeting", 600, 660)).unwrap();
    assert!(!fourth.exists());
    let external = event("External", 660, 720).encode().unwrap();
    fs::write(&fourth, &external).unwrap();
    assert!(app.store.save().is_err());
    assert_eq!(fs::read_to_string(&fourth).unwrap(), external);
    assert_eq!(app.store.events.len(), 4);
}

#[test]
fn title_filenames_preserve_unicode_and_sanitize_paths_and_long_titles() {
    let (_dir, mut app) = app();
    for (title, name) in [
        ("  Café 日本語 🗓️  ", "Café 日本語 🗓️.md"),
        ("Plan/Review", "Plan-Review.md"),
        ("Plan:Review", "Plan-Review (2).md"),
        ("...", "Event.md"),
        ("CON", "_CON.md"),
        ("LPT1.txt", "_LPT1.txt.md"),
    ] {
        app.store.create_event(event(title, 420, 480)).unwrap();
        let record = app
            .store
            .events
            .iter()
            .find(|record| record.facts().title == title)
            .unwrap();
        assert_eq!(record.path.parent().unwrap(), app.store.root.join("events"));
        assert_eq!(record.path.file_name().unwrap(), name);
        assert_eq!(record.document.body, "\nKeep **my notes**.\n\n");
    }
    let title = "../Folder\\Note?*\"<>|#[x]^...";
    app.store.create_event(event(title, 420, 480)).unwrap();
    let record = app
        .store
        .events
        .iter()
        .find(|record| record.facts().title == title)
        .unwrap();
    let name = record.path.file_name().unwrap().to_str().unwrap();
    assert_eq!(record.path.parent().unwrap(), app.store.root.join("events"));
    assert!(!name.contains([
        '/', '\\', ':', '?', '*', '"', '<', '>', '|', '#', '[', ']', '^'
    ]));
    assert!(!name.starts_with('.'));
    let title = "é".repeat(200);
    app.store.create_event(event(&title, 480, 540)).unwrap();
    app.store.create_event(event(&title, 540, 600)).unwrap();
    let long: Vec<_> = app
        .store
        .events
        .iter()
        .filter(|record| record.facts().title == title)
        .collect();
    assert_eq!(long.len(), 2);
    assert_ne!(long[0].path, long[1].path);
    for record in long {
        assert!(record.path.file_name().unwrap().to_str().unwrap().len() < 255);
    }
    app.store.save().unwrap();
    let reopened = Store::open(app.store.root.clone()).unwrap();
    assert_eq!(reopened.events.len(), 9);
}

#[test]
fn task_title_filenames_keep_duplicate_links_distinct_and_survive_title_edits() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    let first_path = app.store.tasks[0].path.clone();
    let first_link = app.store.tasks[0].link();
    assert_eq!(first_path.file_name().unwrap(), "Write proposal.md");
    assert!(!first_path.exists());
    app.store
        .create_task(app.store.tasks[0].document.clone())
        .unwrap();
    let second_path = app.store.root.join("tasks/Write proposal (2).md");
    let second_link = app
        .store
        .tasks
        .iter()
        .find(|task| task.path == second_path)
        .unwrap()
        .link();
    assert_ne!(first_link, second_link);
    for (link, start, end) in [(&first_link, 420, 480), (&second_link, 480, 510)] {
        let mut work = event("Write proposal", start, end);
        work.facts.task = Some(link.clone());
        app.store.create_event(work).unwrap();
    }
    app.store.save().unwrap();
    let original = app.store.raw(&first_path).unwrap();
    let mut renamed = app
        .store
        .tasks
        .iter()
        .find(|task| task.path == first_path)
        .unwrap()
        .document
        .clone();
    renamed.facts.title = "Renamed proposal".into();
    app.store
        .editor_finished(
            &first_path,
            original.clone(),
            Some(renamed.encode().unwrap()),
        )
        .unwrap();
    app.store.save().unwrap();
    assert!(first_path.is_file() && second_path.is_file());
    assert!(!first_path.with_file_name("Renamed proposal.md").exists());
    let reopened = Store::open(app.store.root.clone()).unwrap();
    for (path, link, minutes) in [
        (&first_path, &first_link, 60),
        (&second_path, &second_link, 30),
    ] {
        let task = reopened
            .tasks
            .iter()
            .find(|task| &task.path == path)
            .unwrap();
        assert_eq!(&task.link(), link);
        assert_eq!(reopened.allocated(task), minutes);
    }
    assert_eq!(
        reopened
            .tasks
            .iter()
            .find(|task| task.path == first_path)
            .unwrap()
            .facts()
            .title,
        "Renamed proposal"
    );
    app.store.undo().unwrap();
    app.store.save().unwrap();
    assert_eq!(fs::read_to_string(first_path).unwrap(), original);
}

fn command(app: &mut App, text: &str) {
    character(app, ':');
    for key in text.chars() {
        character(app, key);
    }
    press(app, KeyCode::Enter);
}

#[test]
fn zz_saves_all_pending_records_and_settings_before_exiting() {
    let (dir, mut app) = app();
    add_task(&mut app);
    app.store
        .create_event(event("New event", 420, 480))
        .unwrap();
    command(&mut app, "set editor vi");
    let event_path = app.store.events[0].path.clone();
    assert!(!event_path.exists());
    assert!(!app.store.tasks[0].path.exists());
    assert!(!dir.path().join("config.yaml").exists());
    character(&mut app, 'Z');
    assert_eq!(app.quit_prefix(), Some('Z'));
    assert!(!event_path.exists());
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('Z'), KeyModifiers::NONE))
            .unwrap(),
        Effect::Quit
    );
    let loaded = Store::open(dir.path().to_path_buf()).unwrap();
    assert_eq!(loaded.events[0].facts().title, "New event");
    assert_eq!(loaded.tasks.len(), 1);
    assert_eq!(
        Config::load(&dir.path().join("config.yaml"))
            .unwrap()
            .editor
            .as_deref(),
        Some("vi")
    );
}

#[test]
fn w_saves_without_exiting_and_discard_quits_keep_only_the_last_save() {
    for prefix in ['Z', 'Q'] {
        let (dir, mut app) = app();
        app.store
            .create_event(event("Saved event", 420, 480))
            .unwrap();
        command(&mut app, "set editor vi");
        assert!(!app.store.events[0].path.exists());
        command(&mut app, "w");
        assert!(matches!(app.mode, Mode::Browse));
        let saved_path = app.store.events[0].path.clone();
        let original = fs::read(&saved_path).unwrap();
        app.store
            .update_event(&saved_path, event("Unsaved edit", 420, 490))
            .unwrap();
        app.store
            .create_event(event("Unsaved creation", 480, 540))
            .unwrap();
        add_task(&mut app);
        command(&mut app, "set editor emacs");
        // Reload retains staged changes; it does not implicitly save or discard them.
        character(&mut app, 'r');
        assert_eq!(app.store.events.len(), 2);
        assert_eq!(fs::read(&saved_path).unwrap(), original);
        assert_eq!(
            app.handle(KeyEvent::new(KeyCode::Char(prefix), KeyModifiers::NONE))
                .unwrap(),
            Effect::None
        );
        assert_eq!(
            app.handle(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::NONE))
                .unwrap(),
            Effect::Quit
        );
        drop(app);
        let loaded = Store::open(dir.path().to_path_buf()).unwrap();
        assert_eq!(loaded.events.len(), 1);
        assert_eq!(loaded.events[0].facts().title, "Saved event");
        assert!(loaded.tasks.is_empty());
        assert_eq!(
            Config::load(&dir.path().join("config.yaml"))
                .unwrap()
                .editor
                .as_deref(),
            Some("vi")
        );
    }
}

#[test]
fn qq_discards_deletions_and_undo_after_w_does_not_write() {
    let (dir, mut app) = app();
    app.store
        .create_event(event("Saved event", 420, 480))
        .unwrap();
    command(&mut app, "w");
    let path = app.store.events[0].path.clone();
    let original = fs::read(&path).unwrap();
    character(&mut app, 'u');
    assert!(app.store.events.is_empty());
    assert_eq!(fs::read(&path).unwrap(), original);
    character(&mut app, 'Q');
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::NONE))
            .unwrap(),
        Effect::Quit
    );
    drop(app);
    let mut loaded = Store::open(dir.path().to_path_buf()).unwrap();
    assert_eq!(loaded.events.len(), 1);
    loaded.delete(&path).unwrap();
    assert!(path.exists());
    loaded.save().unwrap();
    assert!(!path.exists());
    loaded.undo().unwrap();
    assert!(!path.exists());
    loaded.save().unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn quit_prefixes_cancel_or_reset_and_are_literal_in_forms() {
    let (_dir, mut app) = app();
    character(&mut app, 'Z');
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.quit_prefix(), None);
    character(&mut app, 'Q');
    character(&mut app, 'l');
    assert_eq!(app.quit_prefix(), None);
    assert_eq!(app.time, Time(435));
    character(&mut app, 'a');
    character(&mut app, 'a');
    for key in "ZZ ZQ QQ".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.store.events[0].facts().title, "ZZ ZQ QQ");
}

#[test]
fn failed_w_and_zz_keep_the_app_open_and_do_not_overwrite_external_edits() {
    let (dir, mut app) = app();
    app.store.create_event(event("Original", 420, 480)).unwrap();
    add_task(&mut app);
    command(&mut app, "w");
    let path = app.store.events[0].path.clone();
    let original = fs::read(&path).unwrap();
    app.store
        .update_event(&path, event("Pending edit", 420, 490))
        .unwrap();
    let task_path = app.store.tasks[0].path.clone();
    app.store.delete(&task_path).unwrap();
    let external = "changed externally";
    fs::write(&task_path, external).unwrap();
    command(&mut app, "w");
    assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_some()));
    assert_eq!(fs::read(&path).unwrap(), original);
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    character(&mut app, 'Z');
    assert!(
        app.handle(KeyEvent::new(KeyCode::Char('Z'), KeyModifiers::NONE))
            .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), original);
    character(&mut app, 'Q');
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::NONE))
            .unwrap(),
        Effect::Quit
    );
    drop(app);
    assert_eq!(fs::read_to_string(&task_path).unwrap(), external);
    assert_eq!(fs::read_dir(dir.path().join("events")).unwrap().count(), 1);
}

#[test]
fn editor_commands_save_quoted_arguments_and_preserve_other_settings() {
    let (dir, mut app) = app();
    let path = dir.path().join("config.yaml");
    fs::write(&path, "start_hour: 6\nend_hour: 23\nslot_minutes: 30\n").unwrap();
    command(&mut app, "set editor code --wait");
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.config.editor_command(), "code --wait");
    assert!(Config::load(&path).unwrap().editor.is_none());
    command(&mut app, "w");
    let config = Config::load(&path).unwrap();
    assert_eq!(config.editor.as_deref(), Some("code --wait"));
    assert_eq!(
        (config.start_hour, config.end_hour, config.slot_minutes),
        (6, 23, 30)
    );

    press(&mut app, KeyCode::Tab);
    command(&mut app, "set editor=\"/path with spaces/editor\" --wait");
    command(&mut app, "w");
    assert_eq!(app.screen, Screen::Tasks);
    assert_eq!(Config::load(&path).unwrap().editor, app.config.editor);
    assert_eq!(
        app.config.editor_command(),
        "\"/path with spaces/editor\" --wait"
    );
    command(&mut app, "set editor?");
    assert_eq!(
        app.message.as_deref(),
        Some("Editor: \"/path with spaces/editor\" --wait")
    );
}

#[test]
fn invalid_and_cancelled_commands_leave_settings_unchanged() {
    let (dir, mut app) = app();
    let path = dir.path().join("config.yaml");
    command(&mut app, "set editor nvim");
    command(&mut app, "w");
    let saved = fs::read_to_string(&path).unwrap();
    for input in [
        "set editor=",
        "set editor \"nvim",
        "set editor ''",
        "set other nvim",
        "bogus",
    ] {
        command(&mut app, input);
        assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_some()));
        assert_eq!(app.config.editor.as_deref(), Some("nvim"));
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Esc);
    }
    character(&mut app, ':');
    for key in "set editor emacs".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(fs::read_to_string(&path).unwrap(), saved);
    fs::write(&path, "start_hour: invalid\n").unwrap();
    command(&mut app, "set editor emacs");
    assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_some()));
    assert_eq!(app.config.editor.as_deref(), Some("nvim"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "start_hour: invalid\n");
}

#[test]
fn a_and_enter_finish_sizing_and_a_still_types_in_event_titles() {
    for key in [KeyCode::Char('a'), KeyCode::Enter] {
        let (_dir, mut app) = app();
        character(&mut app, 'a');
        character(&mut app, 'l');
        press(&mut app, key);
        assert!(matches!(app.mode, Mode::Form(_)));
        for character_value in "a day of work".chars() {
            character(&mut app, character_value);
        }
        assert!(app.store.events.is_empty());
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.store.events[0].facts().title, "a day of work");
        assert_eq!(app.store.events[0].facts().start, Time(420));
        assert_eq!(app.store.events[0].facts().end, Time(450));
    }
}

#[test]
fn storage_roundtrip_preserves_prose_extras_and_exact_undo() {
    let (dir, mut app) = app();
    let path = dir.path().join("events/personal.md");
    let original = "---\ntitle: Handwritten\ndate: 2026-09-21\nstart: '07:00'\nend: '08:00'\nlocation: Kitchen # preserve on undo\n---\n\n# Notes\nUnicode café 日本語\n\n";
    fs::write(&path, original).unwrap();
    app.store.reload().unwrap();
    let mut document = app.store.events[0].document.clone();
    document.facts.end = Time(510);
    app.store.update_event(&path, document).unwrap();
    app.store.save().unwrap();
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .ends_with("\n\n# Notes\nUnicode café 日本語\n\n")
    );
    assert_eq!(
        app.store.events[0].facts().extra["location"].as_str(),
        Some("Kitchen")
    );
    app.store.undo().unwrap();
    app.store.save().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn refuses_to_overwrite_external_changes_on_edit_or_undo() {
    let (_dir, mut app) = app();
    app.store.create_event(event("Original", 420, 480)).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let external = event("External", 420, 480).encode().unwrap();
    fs::write(&path, &external).unwrap();
    assert!(
        app.store
            .update_event(&path, event("Stale", 420, 490))
            .is_err()
    );
    assert!(app.store.undo().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    app.store.reload().unwrap();
    assert_eq!(app.store.events[0].facts().title, "External");
}

#[cfg(unix)]
#[test]
fn mutations_validate_the_entire_calendar_and_preserve_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let (dir, mut app) = app();
    app.store.create_event(event("Original", 420, 480)).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let original = fs::read(&path).unwrap();
    app.store
        .update_event(&path, event("Updated", 420, 490))
        .unwrap();
    app.store.save().unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    app.store.undo().unwrap();
    app.store.save().unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    let invalid = dir.path().join("tasks/invalid.md");
    fs::write(&invalid, "invalid YAML document").unwrap();
    assert!(
        app.store
            .update_event(&path, event("Rejected", 420, 500))
            .is_err()
    );
    assert!(app.store.delete(&path).is_err());
    assert!(app.store.reload().is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(app.store.events[0].facts().title, "Original");
}

#[test]
fn viewing_friendly_task_links_preserves_exact_bytes_and_undo_history() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    let link = app.store.tasks[0].link();
    let mut work = event("Work", 420, 480);
    work.facts.task = Some(link.clone());
    app.store.create_event(work).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let formatted = app.store.raw(&path).unwrap().replace(
        "title: Work",
        "# Keep this comment and quoting\ntitle: 'Work'",
    );
    fs::write(&path, &formatted).unwrap();
    app.store.reload().unwrap();
    app.store.clear_history();
    let friendly = app.store.editor_text(&path).unwrap();
    let shown = Document::<Event>::parse(&friendly).unwrap();
    assert_eq!(shown.facts.task.as_deref(), Some("Write proposal"));
    assert_eq!(shown.body, app.store.events[0].document.body);
    assert!(!friendly.contains(&link));
    app.store
        .editor_finished(&path, formatted.clone(), Some(friendly))
        .unwrap();
    assert_eq!(app.store.raw(&path).unwrap(), formatted);
    assert!(!app.store.undo().unwrap());
    app.store.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), formatted);
}

#[test]
fn task_names_in_editor_relink_unlink_undo_and_survive_rename_and_restart() {
    let (dir, mut app) = app();
    add_task(&mut app);
    let first_link = app.store.tasks[0].link();
    let mut second = app.store.tasks[0].document.clone();
    second.facts.title = "Review: \"draft\" #2".into();
    second.facts.deadline = second
        .facts
        .deadline
        .map(|date| date + chrono::Duration::days(1));
    app.store.create_task(second).unwrap();
    let second_link = app.store.tasks[1].link();
    app.store.create_event(event("Work", 420, 480)).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let original = app.store.raw(&path).unwrap();
    let mut edit = Document::<Event>::parse(&app.store.editor_text(&path).unwrap()).unwrap();
    edit.facts.task = Some("Write proposal".into());
    app.store
        .editor_finished(&path, original.clone(), Some(edit.encode().unwrap()))
        .unwrap();
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);
    assert_eq!(app.store.events[0].facts().task.as_ref(), Some(&first_link));

    edit.facts.task = Some("Review: \"draft\" #2".into());
    edit.facts.end = Time(495);
    let before_relink = app.store.raw(&path).unwrap();
    app.store
        .editor_finished(&path, before_relink.clone(), Some(edit.encode().unwrap()))
        .unwrap();
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 0);
    assert_eq!(app.store.allocated(&app.store.tasks[1]), 75);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    assert_eq!(
        app.store.events[0].facts().task.as_ref(),
        Some(&second_link)
    );

    let linked = app.store.raw(&path).unwrap();
    edit.facts.task = Some(String::new());
    app.store
        .editor_finished(&path, linked.clone(), Some(edit.encode().unwrap()))
        .unwrap();
    assert!(app.store.events[0].facts().task.is_none());
    assert_eq!(app.store.allocated(&app.store.tasks[1]), 0);
    app.store.undo().unwrap();
    assert_eq!(app.store.raw(&path).unwrap(), linked);
    assert_eq!(app.store.allocated(&app.store.tasks[1]), 75);
    app.store.undo().unwrap();
    assert_eq!(app.store.raw(&path).unwrap(), before_relink);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);

    let task_path = app.store.tasks[0].path.clone();
    let before_task = app.store.raw(&task_path).unwrap();
    let mut renamed = app.store.tasks[0].document.clone();
    renamed.facts.title = "Renamed proposal".into();
    app.store
        .editor_finished(&task_path, before_task, Some(renamed.encode().unwrap()))
        .unwrap();
    let shown = Document::<Event>::parse(&app.store.editor_text(&path).unwrap()).unwrap();
    assert_eq!(shown.facts.task.as_deref(), Some("Renamed proposal"));
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);
    app.store.save().unwrap();
    let reopened = Store::open(dir.path().to_path_buf()).unwrap();
    assert_eq!(reopened.events[0].facts().task.as_ref(), Some(&first_link));
    assert_eq!(reopened.allocated(&reopened.tasks[0]), 60);
}

#[test]
fn duplicate_and_unknown_task_names_never_silently_change_links() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    let mut duplicate = app.store.tasks[0].document.clone();
    duplicate.facts.deadline = duplicate
        .facts
        .deadline
        .map(|date| date + chrono::Duration::days(1));
    app.store.create_task(duplicate).unwrap();
    let link = app.store.tasks[1].link();
    let mut work = event("Work", 420, 480);
    work.facts.task = Some(link.clone());
    app.store.create_event(work).unwrap();
    let path = app.store.events[0].path.clone();
    let before = app.store.raw(&path).unwrap();
    let mut shown = Document::<Event>::parse(&app.store.editor_text(&path).unwrap()).unwrap();
    shown.facts.title = "Edited event".into();
    app.store
        .editor_finished(&path, before, Some(shown.encode().unwrap()))
        .unwrap();
    assert_eq!(app.store.events[0].facts().task.as_ref(), Some(&link));
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 0);
    assert_eq!(app.store.allocated(&app.store.tasks[1]), 60);

    shown.facts.task = None;
    let before = app.store.raw(&path).unwrap();
    app.store
        .editor_finished(&path, before, Some(shown.encode().unwrap()))
        .unwrap();
    let unlinked = app.store.raw(&path).unwrap();
    shown.facts.task = Some("Write proposal".into());
    let error = app
        .store
        .editor_finished(&path, unlinked.clone(), Some(shown.encode().unwrap()))
        .unwrap_err();
    let message = format!("{error:#}");
    assert!(message.contains("Several tasks"));
    assert!(message.contains(&app.store.tasks[0].link()));
    assert!(message.contains(&app.store.tasks[1].link()));
    assert!(app.store.events[0].facts().task.is_none());
    assert!(app.store.save().is_err());
    app.store.undo().unwrap();
    assert_eq!(app.store.raw(&path).unwrap(), unlinked);

    shown.facts.task = Some("Typo".into());
    let invalid = shown.encode().unwrap();
    let error = app
        .store
        .editor_finished(&path, unlinked, Some(invalid.clone()))
        .unwrap_err();
    assert!(format!("{error:#}").contains("No task named"));
    assert_eq!(app.store.editor_text(&path).unwrap(), invalid);
    assert!(app.store.save().is_err());
    shown.facts.task = Some(link.clone());
    app.store
        .editor_finished(&path, invalid, Some(shown.encode().unwrap()))
        .unwrap();
    assert_eq!(app.store.events[0].facts().task.as_ref(), Some(&link));
    app.store.save().unwrap();
    // An event with a deleted task keeps its explicit reference editable.
    let task_path = app.store.tasks[1].path.clone();
    app.store.delete(&task_path).unwrap();
    let orphaned = app.store.raw(&path).unwrap();
    assert_eq!(app.store.editor_text(&path).unwrap(), orphaned);
}

#[test]
fn invalid_editor_changes_can_be_undone() {
    let (_dir, mut app) = app();
    app.store.create_event(event("Original", 420, 480)).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let original = fs::read_to_string(&path).unwrap();
    assert!(
        app.store
            .editor_finished(&path, original.clone(), Some("broken front matter".into()))
            .is_err()
    );
    assert!(app.store.save().is_err());
    assert_eq!(app.store.raw(&path).unwrap(), "broken front matter");
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    app.store.undo().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn deleting_tasks_keeps_all_linked_event_files() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    let link = app.store.tasks[0].link();
    for delta in [-1i64, 1] {
        let mut document = event("Work", 420, 480);
        document.facts.date += chrono::Duration::days(delta);
        document.facts.task = Some(link.clone());
        app.store.create_event(document).unwrap();
    }
    let path = app.store.tasks[0].path.clone();
    app.store.save().unwrap();
    app.store.delete(&path).unwrap();
    app.store.save().unwrap();
    assert_eq!(app.store.events.len(), 2);
    assert!(app.store.events.iter().all(|e| e.path.exists()));
    app.store.undo().unwrap();
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 120);
}

#[test]
fn editing_task_links_estimates_and_deadlines_recalculates_allocation_and_order() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    let task_path = app.store.tasks[0].path.clone();
    let task_link = app.store.tasks[0].link();
    let mut later_task = app.store.tasks[0].document.clone();
    later_task.facts.title = "Later task".into();
    later_task.facts.deadline = later_task
        .facts
        .deadline
        .map(|date| date + chrono::Duration::days(2));
    app.store.create_task(later_task).unwrap();
    let mut work = event("Work", 420, 480);
    work.facts.date -= chrono::Duration::days(1); // Past allocations also count.
    app.store.create_event(work).unwrap();
    let event_path = app.store.events[0].path.clone();
    let event_before = app.store.raw(&event_path).unwrap();
    let mut linked = app.store.events[0].document.clone();
    linked.facts.task = Some(task_link);
    app.store
        .editor_finished(&event_path, event_before, Some(linked.encode().unwrap()))
        .unwrap();
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 60);
    let task_before = app.store.raw(&task_path).unwrap();
    let mut changed = app.store.tasks[0].document.clone();
    changed.facts.minutes = 180;
    changed.facts.deadline = changed
        .facts
        .deadline
        .map(|date| date + chrono::Duration::days(3));
    app.store
        .editor_finished(&task_path, task_before, Some(changed.encode().unwrap()))
        .unwrap();
    assert_eq!(app.store.tasks[1].path, task_path);
    assert_eq!(
        app.store.tasks[1]
            .facts()
            .unblocked(app.store.allocated(&app.store.tasks[1])),
        120
    );
    // Extra allocations saturate at zero instead of wrapping or rejecting work.
    let mut extra = linked;
    extra.facts.end = Time(600);
    app.store.create_event(extra).unwrap();
    assert_eq!(
        app.store.tasks[1]
            .facts()
            .unblocked(app.store.allocated(&app.store.tasks[1])),
        0
    );
}

#[test]
fn invalid_forms_do_not_write_and_escape_discards() {
    let (_dir, mut app) = app();
    character(&mut app, 'a');
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_some()));
    assert!(app.store.events.is_empty());
    character(&mut app, '日');
    press(&mut app, KeyCode::Esc);
    assert!(
        matches!(&app.mode, Mode::Form(form) if form.editor.mode == callen::text_input::EditMode::Normal)
    );
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.mode, Mode::Browse));
    assert!(app.store.events.is_empty());
    let mut form = Form::event(date(), Time(1410), None);
    form.fields[0].value = "Late event".into();
    form.fields[3].value = "24:00".into();
    assert!(form.submit().is_ok());
    form.fields[3].value = "12am".into();
    assert!(
        matches!(form.submit().unwrap(), callen::form::Submission::Event(document) if document.facts.end == Time(1440))
    );
    form.fields[3].value = "2h".into();
    assert!(form.submit().is_err());
}

#[test]
fn carrying_survives_cancelled_form_until_escape() {
    let (_dir, mut app) = app();
    add_task(&mut app);
    press(&mut app, KeyCode::Tab);
    character(&mut app, 'A');
    character(&mut app, 'o'); // Details are optional during the placement preview.
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert!(app.carried_task.is_some());
    press(&mut app, KeyCode::Esc);
    assert!(app.carried_task.is_none());
}

#[test]
fn navigation_pans_time_and_crosses_weeks() {
    let (_dir, mut app) = app();
    app.fit_width(50);
    for _ in 0..100 {
        character(&mut app, 'l');
    }
    assert_eq!(app.time, Time(1425));
    assert!(app.view_start > 420);
    for _ in 0..100 {
        character(&mut app, 'h');
    }
    assert_eq!(app.time, Time(0));
    assert_eq!(app.view_start, 0);
    character(&mut app, 'k');
    assert_eq!(app.week_start(), date() - Days::new(1));
    assert_eq!(app.first_date, app.week_start());
    character(&mut app, 'k');
    assert_eq!(app.first_date, date() - Days::new(8));
    character(&mut app, 'j');
    assert_eq!(app.first_date, date() - Days::new(1));
}

#[test]
fn unsupported_recurrence_alias_is_rejected_without_changing_files() {
    let (dir, mut app) = app();
    let mut document = event("Series", 420, 480);
    document
        .facts
        .extra
        .insert("recurrence".into(), "FREQ=WEEKLY".into());
    let path = dir.path().join("events/series.md");
    let raw = document.encode().unwrap();
    fs::write(&path, &raw).unwrap();
    assert!(app.store.reload().is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), raw);
}

#[test]
fn renders_all_screens_at_small_and_large_terminal_sizes() {
    let (_dir, mut app) = app();
    app.store
        .create_event(event("Prototype", 420, 480))
        .unwrap();
    add_task(&mut app);
    for (width, height) in [(1, 1), (30, 8), (44, 16), (44, 20), (80, 24), (140, 45)] {
        app.fit_width(width);
        for screen in [Screen::Calendar, Screen::Tasks] {
            app.screen = screen;
            for mode in [
                Mode::Browse,
                Mode::Help { scroll: 0 },
                Mode::Form(Form::event(date(), Time(420), None)),
                Mode::Form(Form::task(date())),
                Mode::Form(Form::command()),
            ] {
                app.mode = mode;
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
                let text: String = terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .map(|c| c.symbol())
                    .collect();
                assert!(!text.trim().is_empty());
                if width >= 44
                    && height >= 20
                    && matches!(app.mode, Mode::Browse)
                    && screen == Screen::Calendar
                {
                    assert!(text.contains("Proto"));
                    assert!(!text.contains("Esc"));
                }
            }
        }
    }
}

#[test]
fn empty_ui_uses_terminal_colours_and_no_font_emphasis() {
    use ratatui::style::{Color, Modifier};
    let (_dir, mut app) = app();
    app.fit_width(100);
    for screen in [Screen::Calendar, Screen::Tasks] {
        app.screen = screen;
        for mode in [
            Mode::Browse,
            Mode::Help { scroll: 0 },
            Mode::Form(Form::event(date(), Time(420), None)),
        ] {
            app.mode = mode;
            let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            for cell in &terminal.backend().buffer().content {
                assert!(matches!(
                    cell.fg,
                    Color::Reset | Color::Indexed(237) | Color::Indexed(238) | Color::Indexed(244)
                ));
                assert!(matches!(cell.bg, Color::Reset | Color::Indexed(237)));
                assert!(!cell.modifier.intersects(Modifier::BOLD | Modifier::ITALIC));
            }
        }
    }
}

#[test]
fn cursor_fills_whole_cell_after_movement_pan_and_resize() {
    use ratatui::style::{Color, Modifier};
    let (_dir, mut app) = app();
    for (width, height) in [(44, 20), (81, 24), (110, 28), (140, 45)] {
        app.fit_width(width);
        for _ in 0..50 {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            let buffer = terminal.backend().buffer();
            let mut highlighted = Vec::new();
            for y in 0..height {
                for x in 0..width {
                    if buffer[(x, y)].bg == Color::Indexed(237)
                        || buffer[(x, y)].fg == Color::Indexed(237)
                    {
                        highlighted.push((x, y));
                    }
                }
            }
            let &(left, top) = highlighted.first().unwrap();
            let &(right, bottom) = highlighted.last().unwrap();
            let day = (app.date - app.first_date).num_days() as u16;
            let column = (app.time.0 - app.view_start) / app.config.slot_minutes;
            assert_eq!(left, 11 + column * 2);
            assert_eq!(right, left + 1);
            assert_eq!(top, 5 + day * ((height - 6) / 7));
            assert_eq!(bottom, 4 + (day + 1) * ((height - 6) / 7));
            assert_eq!(
                highlighted.len(),
                usize::from((right - left + 1) * (bottom - top + 1))
            );
            for y in top..=bottom {
                assert_eq!(buffer[(left, y)].symbol(), "▏");
                assert_eq!(buffer[(right + 1, y)].symbol(), "▏");
                for x in left..=right {
                    assert_eq!(buffer[(x, y)].bg, Color::Indexed(237));
                    assert!(
                        !buffer[(x, y)]
                            .modifier
                            .intersects(Modifier::REVERSED | Modifier::DIM)
                    );
                }
                assert_eq!(buffer[(left - 1, y)].bg, Color::Reset);
                assert_eq!(buffer[(right + 1, y)].bg, Color::Reset);
            }
            for x in left..=right {
                for y in [top - 1, bottom] {
                    assert!(buffer[(x, y)].modifier.contains(Modifier::UNDERLINED));
                    assert_eq!(buffer[(x, y)].underline_color, Color::Indexed(243));
                }
            }
            character(&mut app, 'l');
            character(&mut app, 'j');
        }
    }
}

#[test]
fn grid_crossings_preserve_distinct_hour_and_quarter_hour_brightness() {
    use ratatui::style::{Color, Modifier};
    let (_dir, mut app) = app();
    for step in [15, 30, 60] {
        app.config.slot_minutes = step;
        app.fit_width(80);
        for start in [420, 435, 450] {
            app.view_start = start;
            app.time = Time(start);
            let mut terminal = Terminal::new(TestBackend::new(80, 28)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            let buffer = terminal.backend().buffer();
            let right = 11 + app.visible_slots * 2;
            for day in 0..=7 {
                let y = 4 + day * 3;
                for x in 11..right {
                    assert!(buffer[(x, y)].modifier.contains(Modifier::UNDERLINED));
                    assert_eq!(buffer[(x, y)].underline_color, Color::Indexed(243));
                }
            }
            for column in 1..app.visible_slots {
                let x = 11 + column * 2;
                let hour = (start + column * step).is_multiple_of(60);
                for y in 5..=25 {
                    let cell = &buffer[(x, y)];
                    assert_eq!(
                        cell.fg,
                        if hour {
                            Color::Indexed(244)
                        } else {
                            Color::Indexed(238)
                        }
                    );
                    assert!(!cell.modifier.contains(Modifier::DIM));
                    assert_eq!(cell.symbol(), "▏");
                }
            }
        }
    }
}

#[test]
fn event_and_cursor_fill_the_same_cells_without_covering_day_rules() {
    use ratatui::style::Color;
    for (width, height) in [(44, 20), (100, 45)] {
        let (_dir, mut app) = app();
        app.fit_width(width);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let cursor = terminal.backend().buffer().clone();
        app.store.create_event(event("A", 420, 435)).unwrap();
        let mut adjacent = event("B", 435, 450);
        adjacent.facts.color = 3;
        app.store.create_event(adjacent).unwrap();
        character(&mut app, 'j');
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let events = terminal.backend().buffer();
        for y in 0..height {
            for x in 0..width {
                assert_eq!(
                    cursor[(x, y)].bg == Color::Indexed(237)
                        || cursor[(x, y)].fg == Color::Indexed(237),
                    events[(x, y)].bg == Color::Rgb(178, 59, 43)
                        || events[(x, y)].fg == Color::Rgb(178, 59, 43),
                    "event and cursor bounds differ at ({x}, {y})"
                );
                if cursor[(x, y)].underline_color == Color::Indexed(243) {
                    assert_eq!(events[(x, y)].underline_color, Color::Indexed(243));
                    assert!(
                        events[(x, y)]
                            .modifier
                            .contains(ratatui::style::Modifier::UNDERLINED)
                    );
                }
                if cursor[(x, y)].bg == Color::Indexed(237)
                    || cursor[(x, y)].fg == Color::Indexed(237)
                {
                    assert!(
                        events[(x + 2, y)].bg == Color::Rgb(163, 90, 73)
                            || events[(x + 2, y)].fg == Color::Rgb(163, 90, 73)
                    );
                }
            }
        }
    }
}

#[test]
fn task_view_keeps_half_width_titles_and_selected_rows_visible() {
    use ratatui::style::Color;
    let (_dir, mut app) = app();
    for index in 0..12 {
        app.store
            .create_task(Document {
                facts: Task {
                    title: format!("Task {index:02} {}", "Z".repeat(160)),
                    deadline: Some(date() + Days::new(index)),
                    minutes: 90,
                    extra: Default::default(),
                    ..Default::default()
                },
                body: String::new(),
            })
            .unwrap();
    }
    app.screen = Screen::Tasks;
    app.task_index = 11;
    for (width, height) in [(44, 20), (80, 24), (140, 45)] {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let midpoint = 1 + (width - 3) / 2;
        let row_height = ((height - 4) / 12).min(2);
        let slots = (height - 4) / row_height;
        let grid_bottom = 3 + slots * row_height;
        for y in 3..grid_bottom {
            assert_eq!(buffer[(midpoint, y)].symbol(), "▏");
            for x in midpoint..width {
                assert_ne!(
                    buffer[(x, y)].symbol(),
                    "Z",
                    "task title escaped its half of the table"
                );
            }
        }
        let row_start = |index: u16| 3 + index * row_height;
        let selected_y = row_start(11);
        // Selection fills the same uniform row bounds as the table rules.
        let all_text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(all_text.contains("Task 11"));
        assert!(all_text.contains("1–12 of 12"));
        if width == 44 {
            assert!(
                all_text.contains("1h30m"),
                "narrow duration must include its unit"
            );
        }
        for x in 1..width - 2 {
            assert_eq!(buffer[(x, selected_y)].bg, Color::Indexed(237));
        }
        for index in 0..12 {
            app.task_index = index;
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            let buffer = terminal.backend().buffer();
            let selected_y = row_start(index as u16);
            let selected_bottom = row_start(index as u16 + 1) - 1;
            for y in 3..height - 1 {
                for x in 1..width - 2 {
                    let expected = if (selected_y..=selected_bottom).contains(&y) {
                        Color::Indexed(237)
                    } else {
                        Color::Reset
                    };
                    assert_eq!(
                        buffer[(x, y)].bg,
                        expected,
                        "task {index}, {width}×{height}: incorrect fill at ({x}, {y})"
                    );
                }
            }
            for x in 1..width - 2 {
                let bottom = &buffer[(x, selected_bottom)];
                assert!(
                    bottom
                        .modifier
                        .contains(ratatui::style::Modifier::UNDERLINED)
                );
                assert_eq!(bottom.underline_color, Color::Indexed(238));
            }
            assert_eq!(buffer[(midpoint, selected_bottom)].symbol(), "▏");
            assert_eq!(buffer[(midpoint, selected_bottom)].fg, Color::Indexed(238));
        }
        app.task_index = 11;
    }
}

#[test]
fn t_toggles_task_view_and_uppercase_t_goes_to_today() {
    let (_dir, mut app) = app();
    character(&mut app, 't');
    assert_eq!(app.screen, Screen::Tasks);
    assert_eq!(app.date, date());
    character(&mut app, 't');
    assert_eq!(app.screen, Screen::Calendar);
    assert_eq!(app.date, date());
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.screen, Screen::Tasks);
    press(&mut app, KeyCode::Tab);
    character(&mut app, 'T');
    assert_eq!(app.date, chrono::Local::now().date_naive());
    character(&mut app, 'a');
    character(&mut app, 'a');
    character(&mut app, 't');
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "t"));
}

#[test]
fn new_events_default_to_color_two() {
    use callen::form::Submission;
    let (_dir, mut app) = app();
    character(&mut app, 'a');
    press(&mut app, KeyCode::Enter);
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[7].value == "2"));
    character(&mut app, 'R');
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.store.events[0].facts().color, 2);
    app.store.save().unwrap();
    let saved = Store::open(app.store.root.clone()).unwrap();
    assert_eq!(saved.events[0].facts().color, 2);

    let mut form = Form::event(date(), Time(420), None);
    form.fields[0].value = "Palette check".into();
    let Submission::Event(doc) = form.submit().unwrap() else {
        panic!("expected an event");
    };
    assert_eq!(doc.facts.color, 2);
}

#[test]
fn event_palette_uses_warm_earth_tones_without_rewriting_colour_indices() {
    use ratatui::style::Color;
    let palette = [
        Color::Rgb(157, 96, 54),
        Color::Rgb(105, 80, 59),
        Color::Rgb(178, 59, 43),
        Color::Rgb(163, 90, 73),
        Color::Rgb(33, 26, 20),
        Color::Rgb(164, 77, 34),
        Color::Rgb(67, 56, 44),
        Color::Rgb(135, 49, 40),
        Color::Rgb(128, 96, 39),
        Color::Rgb(107, 57, 44),
    ];
    for index in (0..10).chain([10, 255]) {
        let (_dir, mut app) = app();
        let mut doc = event("Earth", 420, 480);
        doc.facts.color = index;
        app.store.create_event(doc).unwrap();
        let path = app.store.events[0].path.clone();
        let original = app.store.raw(&path).unwrap();
        character(&mut app, 'k');
        app.fit_width(100);
        let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(
            buffer[(15, 9)].bg,
            palette[usize::from(index) % palette.len()]
        );
        assert_eq!(buffer[(15, 9)].fg, Color::Reset);
        assert_eq!(app.store.events[0].facts().color, index);
        assert_eq!(app.store.raw(&path).unwrap(), original);
    }
}

#[test]
fn events_fill_their_cells_without_padding_or_reversed_colors() {
    use ratatui::style::{Color, Modifier};
    let (_dir, mut app) = app();
    app.store.create_event(event("Block", 420, 480)).unwrap();
    character(&mut app, 'k');
    for height in [20, 28, 45] {
        app.fit_width(100);
        let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let top = 5 + (height - 6) / 7;
        let bottom = 4 + 2 * ((height - 6) / 7);
        for y in top..=bottom {
            for x in 11..19 {
                assert_eq!(
                    buffer[(x, y)].bg,
                    event_column_color(Color::Rgb(178, 59, 43), x, 11, 19)
                );
                assert!(!buffer[(x, y)].modifier.contains(Modifier::REVERSED));
                assert!(!matches!(buffer[(x, y)].symbol(), "▇" | "▃"));
            }
            assert_eq!(buffer[(11, y)].symbol(), "▏");
            assert_eq!(buffer[(19, y)].symbol(), "▏");
            assert_eq!(buffer[(19, y)].bg, Color::Reset);
        }
        for x in 11..19 {
            assert_eq!(buffer[(x, bottom + 1)].bg, Color::Reset);
            assert!(buffer[(x, bottom)].modifier.contains(Modifier::UNDERLINED));
            assert_eq!(buffer[(x, bottom)].underline_color, Color::Indexed(243));
        }
    }
}

#[test]
fn cursor_preserves_the_event_title_and_neighboring_backgrounds() {
    use ratatui::style::{Color, Modifier};
    let (_dir, mut app) = app();
    app.store
        .create_event(event("Prototype", 420, 540))
        .unwrap();
    app.fit_width(100);
    for height in [20, 28, 45] {
        for column in 0..8 {
            app.time = Time(420 + column * 15);
            let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            let buffer = terminal.backend().buffer();
            let top = 5 + (height - 6) / 7;
            let bottom = 4 + 2 * ((height - 6) / 7);
            let title_y = top + (bottom - top) / 2;
            let title: String = (12..21).map(|x| buffer[(x, title_y)].symbol()).collect();
            assert_eq!(title, "Prototype");
            for x in 11..27 {
                for y in top..=bottom {
                    let expected = if (x - 11) / 2 == column {
                        Color::Indexed(237)
                    } else {
                        event_column_color(Color::Rgb(178, 59, 43), x, 11, 27)
                    };
                    assert_eq!(buffer[(x, y)].bg, expected);
                    assert!(!buffer[(x, y)].modifier.contains(Modifier::REVERSED));
                }
            }
        }
    }
}

fn rendered_title_rows(
    buffer: &ratatui::buffer::Buffer,
    area: ratatui::layout::Rect,
) -> Vec<String> {
    (area.y..area.bottom())
        .map(|y| {
            let mut text = String::new();
            let mut x = area.x;
            while x < area.right() {
                let symbol = buffer[(x, y)].symbol();
                text.push_str(symbol);
                x += ratatui::text::Line::from(symbol).width().max(1) as u16;
            }
            text.trim_end().to_owned()
        })
        .collect()
}

#[test]
fn event_titles_wrap_and_center_with_resize_without_changing_cursor_or_grid_bounds() {
    use ratatui::{
        layout::Rect,
        style::{Color, Modifier},
    };
    let (_dir, mut app) = app();
    for (title, start, end) in [
        ("eat breakfast", 420, 465),
        ("watch show", 480, 525),
        ("work on callen", 540, 630),
    ] {
        app.store.create_event(event(title, start, end)).unwrap();
    }
    for width in [44, 100, 140] {
        for height in [20, 28, 45] {
            app.time = Time(420);
            app.fit_width(width);
            let top = 5 + (height - 6) / 7;
            let bottom = 4 + 2 * ((height - 6) / 7);
            let row_height = bottom - top + 1;
            for (start, end, full_lines) in [
                (420, 465, vec!["eat", "break", "fast"]),
                (480, 525, vec!["watch", "show"]),
                (540, 630, vec!["work on", "callen"]),
            ] {
                let expected = if start == 420 && row_height == 2 {
                    vec!["eat", "brea…"]
                } else {
                    full_lines
                };
                let left = 11 + (start - app.view_start) / 15 * 2;
                let right = 11 + (end - app.view_start) / 15 * 2;
                let text_area = Rect::new(left + 1, top, right - left - 1, row_height);
                for cursor in [start, start + 15] {
                    app.time = Time(cursor);
                    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
                    let buffer = terminal.backend().buffer();
                    let rows = rendered_title_rows(buffer, text_area);
                    let text_top = usize::from(row_height).saturating_sub(expected.len()) / 2;
                    assert!(rows[..text_top].iter().all(String::is_empty));
                    assert_eq!(
                        &rows[text_top..text_top + expected.len()],
                        expected.as_slice()
                    );
                    assert!(
                        rows[text_top + expected.len()..]
                            .iter()
                            .all(String::is_empty)
                    );
                    for y in top..=bottom {
                        assert_eq!(buffer[(left, y)].symbol(), "▏");
                        assert_eq!(buffer[(right, y)].symbol(), "▏");
                        for x in left..right {
                            let cursor_left = 11 + (cursor - app.view_start) / 15 * 2;
                            assert_eq!(
                                buffer[(x, y)].bg,
                                if (cursor_left..cursor_left + 2).contains(&x) {
                                    Color::Indexed(237)
                                } else {
                                    event_column_color(Color::Rgb(178, 59, 43), x, left, right)
                                }
                            );
                        }
                    }
                    for x in left..right {
                        assert!(buffer[(x, bottom)].modifier.contains(Modifier::UNDERLINED));
                        assert_eq!(buffer[(x, bottom)].underline_color, Color::Indexed(243));
                        assert_eq!(buffer[(x, bottom + 1)].bg, Color::Reset);
                    }
                }
            }
        }
    }
}

#[test]
fn narrow_event_titles_keep_unicode_clusters_and_mark_only_overflow() {
    use ratatui::layout::Rect;
    for (title, duration, height, expected) in [
        ("abcdefghij", 30, 28, vec!["abc", "def", "gh…"]),
        ("abcdefghij", 30, 45, vec!["abc", "def", "ghi", "j"]),
        ("cafe\u{301} team", 45, 28, vec!["cafe\u{301}", "team"]),
        ("日本語の予定", 45, 28, vec!["日本", "語の", "予定"]),
        ("日本語の予定", 45, 20, vec!["日本", "語の…"]),
        ("abc👩‍💻XY", 30, 20, vec!["abc", "👩‍💻…"]),
        ("日本", 15, 28, vec!["…", "…"]),
    ] {
        let (_dir, mut app) = app();
        app.store
            .create_event(event(title, 420, 420 + duration))
            .unwrap();
        let path = app.store.events[0].path.clone();
        let original = app.store.raw(&path).unwrap();
        app.fit_width(100);
        let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let top = 5 + (height - 6) / 7;
        let bottom = 4 + 2 * ((height - 6) / 7);
        let rows = rendered_title_rows(
            terminal.backend().buffer(),
            Rect::new(12, top, duration / 15 * 2 - 1, bottom - top + 1),
        );
        let visible: Vec<_> = rows.into_iter().filter(|line| !line.is_empty()).collect();
        assert_eq!(visible, expected, "title {title:?}");
        assert_eq!(app.store.raw(&path).unwrap(), original);
        assert!(!path.exists(), "rendering must not save the buffer");
    }
}

#[test]
fn overlapping_events_do_not_clear_neighboring_backgrounds() {
    use ratatui::style::Color;
    let (_dir, mut app) = app();
    app.store.create_event(event("Behind", 420, 540)).unwrap();
    let mut front = event("In front", 450, 510);
    front.facts.color = 4;
    app.store.create_event(front).unwrap();
    character(&mut app, 'j');
    app.fit_width(100);
    let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    for y in 8..=10 {
        for x in 11..27 {
            let expected = if (15..23).contains(&x) {
                Color::Rgb(255, 255, 255)
            } else {
                event_column_color(Color::Rgb(178, 59, 43), x, 11, 27)
            };
            assert_eq!(buffer[(x, y)].bg, expected);
        }
    }
}

#[test]
fn calendar_stays_one_week_and_uses_terminal_height_after_resizing() {
    let (_dir, mut app) = app();
    for height in [20, 28, 34, 48, 60] {
        app.fit_width(100);
        let mut terminal = Terminal::new(TestBackend::new(100, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let labels = terminal
            .backend()
            .buffer()
            .content
            .chunks(100)
            .map(|row| {
                row[..10]
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
            })
            .filter(|label| {
                ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                    .iter()
                    .any(|day| label.trim_start().starts_with(day))
            })
            .map(|label| label.trim_start()[..3].to_string())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
        assert_eq!(
            terminal.backend().buffer()[(11, 4 + ((height - 6) / 7) * 7)].underline_color,
            ratatui::style::Color::Indexed(243)
        );
    }
}

#[test]
fn arbitrary_minutes_survive_form_storage_and_rendering() {
    let (_dir, mut app) = app();
    character(&mut app, 'a');
    character(&mut app, 'a');
    let Mode::Form(form) = &mut app.mode else {
        panic!("event form expected")
    };
    form.fields[0].value = "Odd minutes".into();
    form.fields[2].value = "09:02".into();
    form.fields[3].value = "10:05".into();
    press(&mut app, KeyCode::Enter);
    app.store.save().unwrap();
    app.store.reload().unwrap();
    let path = app.store.events[0].path.clone();
    let original = fs::read(&path).unwrap();
    app.time = Time(540);
    app.fit_width(130);
    let mut terminal = Terminal::new(TestBackend::new(130, 28)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(text.contains("9:02am–10:05am"));
    assert_eq!(app.store.events[0].facts().start, Time(542));
    assert_eq!(app.store.events[0].facts().end, Time(605));
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn exact_hover_times_remain_visible_while_searching_or_carrying() {
    let (_dir, mut app) = app();
    app.store
        .create_event(event("Odd minutes", 542, 605))
        .unwrap();
    add_task(&mut app);
    for carrying in [false, true] {
        if carrying {
            press(&mut app, KeyCode::Tab);
            character(&mut app, 'A');
            character(&mut app, 'o');
            press(&mut app, KeyCode::Esc);
            press(&mut app, KeyCode::Esc); // Cancel details, retaining carrying in Browse.
        }
        character(&mut app, '/');
        for key in "Odd".chars() {
            character(&mut app, key);
        }
        press(&mut app, KeyCode::Enter);
        for width in [44, 100, 140] {
            app.fit_width(width);
            let mut terminal = Terminal::new(TestBackend::new(width, 28)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            let buffer = terminal.backend().buffer();
            let footer: String = (0..width).map(|x| buffer[(x, 27)].symbol()).collect();
            assert!(footer.contains("9:02am–10:05am"), "{footer}");
            assert!(
                footer.contains(if carrying { "Carrying:" } else { "/Odd" }),
                "{footer}"
            );
            if width == 140 && carrying {
                assert!(footer.contains("/Odd"));
            }
        }
        press(&mut app, KeyCode::Esc);
    }
}

#[cfg(unix)]
#[test]
fn symlinked_record_folders_are_rejected_at_startup_and_before_writes() {
    use std::os::unix::fs::symlink;
    let (dir, mut app) = app();
    app.store.create_event(event("Original", 420, 480)).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let original = fs::read(&path).unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::rename(dir.path().join("events"), outside.path().join("events")).unwrap();
    symlink(outside.path().join("events"), dir.path().join("events")).unwrap();
    assert!(Store::open(dir.path().to_path_buf()).is_err());
    assert!(app.store.reload().is_err());
    assert!(app.store.create_event(event("New", 480, 540)).is_err());
    assert!(
        app.store
            .update_event(&path, event("Edit", 420, 490))
            .is_err()
    );
    assert!(app.store.delete(&path).is_err());
    assert!(app.store.undo().is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(
        fs::read_dir(outside.path().join("events")).unwrap().count(),
        1
    );
    assert_eq!(app.store.events[0].facts().title, "Original");
}

#[test]
fn off_grid_edges_use_partial_slots_and_clip_at_the_view_edges() {
    use ratatui::style::{Color, Modifier};
    let (_dir, mut app) = app();
    app.store
        .create_event(event("Odd minutes", 545, 605))
        .unwrap();
    character(&mut app, 'k');
    app.fit_width(130);
    let mut terminal = Terminal::new(TestBackend::new(130, 28)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    for y in 8..=10 {
        // 09:05 starts partway through its slot; 10:05 ends partway through.
        assert_eq!(buffer[(27, y)].symbol(), "▐");
        assert_eq!(buffer[(35, y)].symbol(), "▌");
        assert_eq!(
            buffer[(35, y)].fg,
            event_column_color(Color::Rgb(178, 59, 43), 35, 27, 36)
        );
        assert_eq!(buffer[(36, y)].bg, Color::Reset);
        for x in [27, 35] {
            assert!(!buffer[(x, y)].modifier.contains(Modifier::REVERSED));
        }
    }
    for (start, end, view_start) in [
        (539, 541, 540),
        (224, 226, 0),
        (0, 1, 0),
        (1439, 1440, 1215),
    ] {
        let path = app.store.events[0].path.clone();
        app.store
            .update_event(&path, event("Tiny", start, end))
            .unwrap();
        app.fit_width(44);
        app.view_start = view_start;
        app.time = Time(view_start);
        let mut terminal = Terminal::new(TestBackend::new(44, 20)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        assert!(terminal.backend().buffer().content.iter().any(|cell| {
            cell.fg == Color::Rgb(178, 59, 43) || cell.bg == Color::Rgb(178, 59, 43)
        }));
    }
}

#[test]
fn q_quantizes_only_the_selected_event_and_undo_restores_exact_minutes() {
    use callen::app::Effect;
    let (_dir, mut app) = app();
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE))
            .unwrap(),
        Effect::None
    );
    app.store.create_event(event("First", 542, 605)).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let original = fs::read(&path).unwrap();
    app.store.create_event(event("Overlap", 543, 608)).unwrap();
    app.time = Time(540);
    character(&mut app, 'q');
    let selected = app.store.events.iter().find(|e| e.path == path).unwrap();
    assert_eq!(
        (selected.facts().start, selected.facts().end),
        (Time(540), Time(600))
    );
    let other = app.store.events.iter().find(|e| e.path != path).unwrap();
    assert_eq!(
        (other.facts().start, other.facts().end),
        (Time(543), Time(608))
    );
    // Repeating q on an aligned event does not add a redundant undo entry.
    character(&mut app, 'q');
    character(&mut app, 'u');
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::NONE))
            .unwrap(),
        Effect::None
    );
}

#[test]
fn quantize_respects_slot_size_short_events_and_midnight() {
    for (step, start, end, expected_start, expected_end) in [
        (15, 542, 605, 540, 600),
        (15, 548, 549, 555, 570),
        (15, 0, 1, 0, 15),
        (15, 1439, 1440, 1425, 1440),
        (30, 555, 615, 570, 630),
        (60, 575, 605, 600, 660),
    ] {
        let (_dir, mut app) = app();
        app.config.slot_minutes = step;
        app.fit_width(130);
        app.store.create_event(event("Snap", start, end)).unwrap();
        app.time = Time(start / step * step);
        character(&mut app, 'q');
        let facts = app.store.events[0].facts();
        assert_eq!(
            (facts.start, facts.end),
            (Time(expected_start), Time(expected_end))
        );
    }
}

#[test]
fn new_event_sizes_in_quarter_hours_before_writing() {
    let (_dir, mut app) = app();
    character(&mut app, 'a');
    assert!(matches!(
        app.mode,
        Mode::Place {
            start: Time(420),
            end: Time(435)
        }
    ));
    for _ in 0..2 {
        character(&mut app, 'l');
    }
    character(&mut app, 'h');
    assert!(app.store.events.is_empty());
    press(&mut app, KeyCode::Enter);
    for key in "New block".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.store.events[0].facts().start, Time(420));
    assert_eq!(app.store.events[0].facts().end, Time(450));
    character(&mut app, 'u');
    assert!(app.store.events.is_empty());
    app.time = Time(1425);
    character(&mut app, 'a');
    character(&mut app, 'l');
    character(&mut app, 'h');
    assert!(matches!(
        app.mode,
        Mode::Place {
            start: Time(1410),
            end: Time(1440)
        }
    ));
    press(&mut app, KeyCode::Esc);
    assert!(app.store.events.is_empty());
    assert_eq!(app.time, Time(1410));
}

#[test]
fn space_exits_stretch_without_reverting() {
    let (_dir, mut app) = app();
    app.store.create_event(event("Work", 420, 480)).unwrap();
    character(&mut app, ' ');
    character(&mut app, 'h');
    character(&mut app, ' ');
    assert!(matches!(app.mode, Mode::Browse));
    assert_eq!(app.store.events[0].facts().start, Time(405));
    character(&mut app, 'u');
    assert_eq!(app.store.events[0].facts().start, Time(420));
}

#[test]
fn go_to_date_shows_containing_week_and_rejects_invalid_input() {
    use chrono::Local;
    let (_dir, mut app) = app();
    character(&mut app, 'g');
    for key in "12-25".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    let target = NaiveDate::from_ymd_opt(Local::now().year(), 12, 25).unwrap();
    assert_eq!(app.date, target);
    assert_eq!(app.first_date.weekday(), Weekday::Sun);
    assert_eq!(app.first_date, app.week_start());
    character(&mut app, 'j');
    assert_eq!(app.first_date, app.week_start());
    character(&mut app, 'g');
    for key in "2026-02-30".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_some()));
    assert_eq!(app.date, target + Days::new(1));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    character(&mut app, 'g');
    for key in "2028-02-29".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    let explicit = NaiveDate::from_ymd_opt(2028, 2, 29).unwrap();
    assert_eq!(app.date, explicit);
    assert_eq!(
        app.first_date,
        NaiveDate::from_ymd_opt(2028, 2, 27).unwrap()
    );
    assert!(app.store.events.is_empty());
}

#[test]
fn startup_and_date_jumps_keep_sunday_weeks_for_every_weekday() {
    let sunday = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
    for day in 0..7 {
        let target = sunday + Days::new(day);
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_path_buf()).unwrap();
        let initial = App::new(store, Config::default(), target);
        assert_eq!(initial.first_date, sunday);
        assert_eq!(initial.week_start(), sunday);

        let (_dir, mut app) = app();
        character(&mut app, 'g');
        for key in target.to_string().chars() {
            character(&mut app, key);
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.date, target);
        assert_eq!(app.first_date, sunday);
        app.fit_width(80);
        assert_eq!(app.first_date, sunday);
        character(&mut app, ']');
        assert_eq!(app.date, target + Days::new(7));
        assert_eq!(app.first_date, sunday + Days::new(7));
        character(&mut app, '[');
        assert_eq!(app.date, target);
        assert_eq!(app.first_date, sunday);
    }
}

#[test]
fn navigation_stops_safely_at_the_supported_date_limits() {
    for (limit, direction) in [(NaiveDate::MIN, '['), (NaiveDate::MAX, ']')] {
        let (_dir, mut app) = app();
        // Pick the first/last complete Sunday–Saturday week.
        let date = if direction == '[' {
            limit + Days::new(7)
        } else {
            limit - Days::new(7)
        };
        character(&mut app, 'g');
        for key in date.to_string().chars() {
            character(&mut app, key);
        }
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.mode, Mode::Browse));
        for _ in 0..10 {
            character(&mut app, direction);
            character(&mut app, if direction == '[' { 'k' } else { 'j' });
        }
        assert_eq!(app.first_date.weekday(), Weekday::Sun);
        assert!(app.first_date.checked_add_days(Days::new(6)).is_some());
        app.fit_width(80);
        let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    }
}

#[test]
fn title_search_jumps_cycles_wraps_and_finds_overlapping_matches() {
    let (_dir, mut app) = app();
    app.fit_width(100);
    app.store.create_event(event("Other", 420, 480)).unwrap();
    app.store
        .create_event(event("Review draft", 425, 450))
        .unwrap();
    let mut later = event("REVIEW final", 900, 930);
    later.facts.date += chrono::Duration::days(20);
    app.store.create_event(later).unwrap();
    character(&mut app, '/');
    for key in "review".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.store.events[app.hovered_event().unwrap()].facts().title,
        "Review draft"
    );
    character(&mut app, 'n');
    assert_eq!(app.date, date() + Days::new(20));
    assert_eq!(
        app.first_date,
        NaiveDate::from_ymd_opt(2026, 10, 11).unwrap()
    );
    assert_eq!(app.time, Time(900));
    character(&mut app, 'n');
    assert_eq!(app.date, date());
    character(&mut app, 'N');
    assert_eq!(app.date, date() + Days::new(20));
    character(&mut app, '/');
    for key in "missing".chars() {
        character(&mut app, key);
    }
    press(&mut app, KeyCode::Enter);
    assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_some()));
    assert_eq!(app.search_query(), Some("review"));
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.search_query(), Some("review"));
    press(&mut app, KeyCode::Esc);
    assert!(app.search_query().is_none());
}
