//! Compact task trees and direct, undoable calendar allocation.
use std::fs;

use callen::{
    app::{App, Mode, Screen},
    calendar::CalendarView,
    config::Config,
    model::{Task, TaskKind, Time},
    storage::{Document, Store},
    ui,
};
use chrono::{Days, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Terminal,
    backend::TestBackend,
    layout::Rect,
    style::{Color, Modifier},
};

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 12).unwrap()
}
fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    (dir, App::new(store, Config::default(), date()))
}
fn key(app: &mut App, code: KeyCode) {
    app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
}
fn press(app: &mut App, ch: char) {
    key(app, KeyCode::Char(ch));
}
fn add(app: &mut App, title: &str, kind: TaskKind, parent: Option<&str>, minutes: u32) {
    app.store
        .create_task(Document {
            facts: Task {
                title: title.into(),
                kind,
                minutes,
                deadline: parent.is_none().then_some(date()),
                parent: parent.map(|name| format!("./{name}.md")),
                ..Default::default()
            },
            body: "\nKeep **notes**.\n".into(),
        })
        .unwrap();
}
fn rows(app: &App) -> Vec<String> {
    app.task_rows()
        .iter()
        .map(|row| app.store.tasks[row.index].facts().title.clone())
        .collect()
}
fn span(app: &App) -> (Time, Time, bool) {
    let Mode::Schedule { start, end, sizing } = app.mode else {
        panic!("expected task preview")
    };
    (start, end, sizing)
}

#[test]
fn groups_start_closed_and_l_toggles_without_moving_selection() {
    let (dir, mut app) = app();
    add(&mut app, "Project", TaskKind::Group, None, 0);
    add(&mut app, "Nested", TaskKind::Group, Some("Project"), 0);
    add(&mut app, "Step", TaskKind::Task, Some("Nested"), 120);
    app.store.save().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let mut app = App::new(store, Config::default(), date());
    press(&mut app, 't');
    assert_eq!(rows(&app), ["Project"]);
    press(&mut app, 'l');
    assert_eq!(rows(&app), ["Project", "Nested"]);
    assert_eq!(app.task_index, 0);
    press(&mut app, 'L');
    assert_eq!(rows(&app), ["Project"]);
    // Lowercase-plus-SHIFT is also a toggle.
    app.handle(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::SHIFT))
        .unwrap();
    press(&mut app, 'j');
    press(&mut app, 'l');
    assert_eq!(rows(&app), ["Project", "Nested", "Step"]);
    press(&mut app, 'l');
    assert_eq!(rows(&app), ["Project", "Nested"]);
    assert_eq!(app.task_index, 1);
    press(&mut app, 'h');
    assert_eq!(app.task_index, 0);
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn deleting_a_collapsed_project_removes_hidden_descendants_and_one_undo_restores_exact_bytes() {
    let (dir, mut app) = app();
    add(&mut app, "Project", TaskKind::Group, None, 0);
    add(&mut app, "Nested", TaskKind::Group, Some("Project"), 0);
    add(&mut app, "Step", TaskKind::Task, Some("Nested"), 120);
    add(&mut app, "Finished", TaskKind::Task, Some("Project"), 30);
    add(&mut app, "Unrelated", TaskKind::Task, None, 45);
    let finished = app
        .store
        .tasks
        .iter()
        .find(|task| task.facts().title == "Finished")
        .unwrap()
        .clone();
    let mut document = finished.document;
    document.facts.completed = true;
    app.store.update_task(&finished.path, document).unwrap();
    app.store.save().unwrap();
    // Include formatting, unknown metadata and comments in the exact undo check.
    let step = dir.path().join("tasks/Step.md");
    fs::write(&step, "---\n# keep this comment\ntitle: Step\nparent: ./Nested.md\nminutes: 120\nowner: me\n---\n\nNotes **stay**.\n").unwrap();
    app.store.reload().unwrap();
    // Allocate once, then verify deletion never touches its event or link.
    press(&mut app, 't');
    press(&mut app, 'l');
    app.task_index = rows(&app).iter().position(|name| name == "Nested").unwrap();
    press(&mut app, 'l');
    app.task_index = rows(&app).iter().position(|name| name == "Step").unwrap();
    press(&mut app, 'A');
    key(&mut app, KeyCode::Enter);
    app.store.save().unwrap();
    let event = app.store.events[0].path.clone();
    let event_bytes = fs::read(&event).unwrap();
    let originals: Vec<_> = app
        .store
        .tasks
        .iter()
        .map(|task| (task.path.clone(), fs::read(&task.path).unwrap()))
        .collect();
    app.store.clear_history();
    press(&mut app, 't');
    app.task_index = 0;
    press(&mut app, 'h');
    assert_eq!(rows(&app), ["Project", "Unrelated"]);
    press(&mut app, 'D');
    assert_eq!(rows(&app), ["Unrelated"]);
    assert_eq!(app.store.tasks.len(), 1);
    assert!(step.exists(), "deletion must wait for save");
    press(&mut app, 'u');
    assert!(!app.store.has_unsaved_changes());
    for (path, bytes) in &originals {
        assert_eq!(app.store.raw(path).unwrap().as_bytes(), bytes);
    }
    app.task_index = 0;
    press(&mut app, 'd');
    app.store.save().unwrap();
    assert!(!step.exists());
    assert_eq!(Store::open(dir.path().into()).unwrap().tasks.len(), 1);
    press(&mut app, 'u');
    assert_eq!(app.store.tasks.len(), 5);
    app.store.save().unwrap();
    for (path, bytes) in originals {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
    assert_eq!(fs::read(event).unwrap(), event_bytes);
    let step = app
        .store
        .tasks
        .iter()
        .find(|task| task.facts().title == "Step")
        .unwrap();
    assert_eq!(app.store.allocated(step), 120);
}

#[test]
fn subtree_deletion_rejects_external_child_conflicts_without_partial_mutation() {
    let (_dir, mut app) = app();
    add(&mut app, "Project", TaskKind::Group, None, 0);
    add(&mut app, "Step", TaskKind::Task, Some("Project"), 60);
    app.store.save().unwrap();
    app.store.clear_history();
    let root = app
        .store
        .tasks
        .iter()
        .find(|task| task.facts().title == "Project")
        .unwrap()
        .path
        .clone();
    let child = app
        .store
        .tasks
        .iter()
        .find(|task| task.facts().title == "Step")
        .unwrap()
        .path
        .clone();
    fs::write(
        &child,
        fs::read_to_string(&child).unwrap().replace("60", "90"),
    )
    .unwrap();
    assert!(app.store.delete(&root).is_err());
    assert_eq!(app.store.tasks.len(), 2);
    assert!(!app.store.has_unsaved_changes());
    assert!(!app.store.undo().unwrap());
}

#[test]
fn unsaved_subgroup_deletion_preserves_siblings_and_undo_restores_project_totals() {
    let (_dir, mut app) = app();
    add(&mut app, "Project", TaskKind::Group, None, 0);
    add(&mut app, "Branch", TaskKind::Group, Some("Project"), 0);
    add(&mut app, "Step", TaskKind::Task, Some("Branch"), 60);
    add(&mut app, "Sibling", TaskKind::Task, Some("Project"), 30);
    let branch = app
        .store
        .tasks
        .iter()
        .find(|task| task.facts().title == "Branch")
        .unwrap()
        .path
        .clone();
    app.store.delete(&branch).unwrap();
    assert_eq!(app.store.tasks.len(), 2);
    let project = app
        .store
        .tasks
        .iter()
        .position(|task| task.facts().title == "Project")
        .unwrap();
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[project].minutes,
        30
    );
    app.store.undo().unwrap();
    assert_eq!(app.store.tasks.len(), 4);
    let project = app
        .store
        .tasks
        .iter()
        .position(|task| task.facts().title == "Project")
        .unwrap();
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[project].minutes,
        90
    );
    app.store.delete(&branch).unwrap();
    app.store.save().unwrap();
    app.store.undo().unwrap();
    app.store.save().unwrap();
    assert!(branch.exists());
    assert_eq!(Store::open(app.store.root.clone()).unwrap().tasks.len(), 4);
}

#[test]
fn named_task_preview_moves_resizes_places_remaining_time_and_undo_releases_allocation() {
    let (dir, mut app) = app();
    add(&mut app, "Project", TaskKind::Group, None, 0);
    add(&mut app, "Draft", TaskKind::Task, Some("Project"), 120);
    app.store.save().unwrap();
    press(&mut app, 'M');
    press(&mut app, 't');
    press(&mut app, 'l');
    press(&mut app, 'j');
    press(&mut app, 'A');
    assert_eq!(app.calendar_view, CalendarView::Week);
    assert_eq!(app.screen, Screen::Calendar);
    assert_eq!(span(&app), (Time(420), Time(540), false));
    assert!(!app.store.has_unsaved_changes());
    let mut terminal = Terminal::new(TestBackend::new(140, 45)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    let title_cells: Vec<_> = buffer
        .content
        .iter()
        .filter(|cell| cell.bg == Color::Indexed(237))
        .collect();
    let title: String = title_cells.iter().map(|cell| cell.symbol()).collect();
    assert!(
        title.contains("Draft"),
        "preview must have the subtask's name"
    );
    press(&mut app, 'l');
    press(&mut app, 'j');
    press(&mut app, 'J');
    assert_eq!(app.date, date() + Days::new(8));
    assert_eq!(span(&app), (Time(435), Time(555), false));
    press(&mut app, ' ');
    press(&mut app, 'h');
    press(&mut app, 'h');
    assert_eq!(span(&app), (Time(435), Time(525), true));
    press(&mut app, ' ');
    press(&mut app, 'h');
    key(&mut app, KeyCode::Enter);
    let event = app.store.events[0].facts();
    assert_eq!(event.title, "Draft");
    assert_eq!((event.start, event.end), (Time(420), Time(510)));
    assert_eq!(event.date, date() + Days::new(8));
    assert_eq!(event.task.as_deref(), Some("../tasks/Draft.md"));
    assert!(app.carried_task.is_none());
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[0].unblocked,
        30
    );
    assert_eq!(Store::open(dir.path().into()).unwrap().events.len(), 0);
    press(&mut app, 't');
    press(&mut app, 'A');
    assert_eq!(span(&app), (Time(420), Time(450), false));
    key(&mut app, KeyCode::Esc);
    assert!(app.carried_task.is_none());
    press(&mut app, 'u');
    assert!(app.store.events.is_empty());
    assert!(!app.store.has_unsaved_changes());
}

#[test]
fn task_blocks_default_to_color_two_and_preserve_it_on_save_and_undo() {
    for placement in [KeyCode::Enter, KeyCode::Char('a')] {
        let (dir, mut app) = app();
        add(&mut app, "Draft", TaskKind::Task, None, 120);
        app.store.save().unwrap();
        app.store.clear_history();
        press(&mut app, 't');
        press(&mut app, 'A');
        key(&mut app, placement);
        let event = &app.store.events[0];
        assert_eq!(event.facts().color, 2);
        assert_eq!(event.facts().task.as_deref(), Some("../tasks/Draft.md"));
        assert_eq!(app.store.allocated(&app.store.tasks[0]), 120);
        assert!(!event.path.exists(), "placement must wait for save");
        app.store.save().unwrap();
        let saved = Store::open(dir.path().into()).unwrap();
        assert_eq!(saved.events[0].facts().color, 2);
        assert_eq!(saved.allocated(&saved.tasks[0]), 120);
        press(&mut app, 'u');
        assert!(app.store.events.is_empty());
        assert_eq!(app.store.allocated(&app.store.tasks[0]), 0);
    }
}

#[test]
fn task_block_details_default_to_color_two_but_allow_an_override() {
    for chosen in [2, 7] {
        let (dir, mut app) = app();
        add(&mut app, "Draft", TaskKind::Task, None, 120);
        app.store.save().unwrap();
        press(&mut app, 't');
        press(&mut app, 'A');
        press(&mut app, 'o');
        let Mode::Form(form) = &app.mode else {
            panic!("expected optional details");
        };
        assert_eq!(form.fields[7].value, "2");
        if chosen != 2 {
            for _ in 0..7 {
                key(&mut app, KeyCode::Tab);
            }
            app.handle(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL))
                .unwrap();
            press(&mut app, char::from(b'0' + chosen));
        }
        key(&mut app, KeyCode::Enter);
        assert_eq!(app.store.events[0].facts().color, chosen);
        app.store.save().unwrap();
        let saved = Store::open(dir.path().into()).unwrap();
        assert_eq!(saved.events[0].facts().color, chosen);
        assert_eq!(saved.allocated(&saved.tasks[0]), 120);
    }
}

#[test]
fn preview_bounds_keep_full_duration_and_cancel_is_not_a_mutation() {
    for minutes in [5, 90, 2000] {
        let (_dir, mut app) = app();
        add(&mut app, "Work", TaskKind::Task, None, minutes);
        app.store.save().unwrap();
        app.time = Time(1425);
        press(&mut app, 't');
        press(&mut app, 'A');
        let duration = minutes.min(1440) as u16;
        assert_eq!(span(&app).1.0 - span(&app).0.0, duration);
        for _ in 0..100 {
            press(&mut app, 'l');
        }
        assert_eq!(span(&app).1, Time(1440));
        press(&mut app, ' ');
        for _ in 0..100 {
            press(&mut app, 'h');
        }
        assert!(span(&app).1 > span(&app).0);
        key(&mut app, KeyCode::Esc);
        assert!(matches!(app.mode, Mode::Browse));
        assert!(app.carried_task.is_none());
        assert!(app.store.events.is_empty());
        assert!(!app.store.has_unsaved_changes());
    }
}

#[test]
fn spreadsheet_shows_tasks_beyond_twelve_when_they_fit() {
    let (_dir, mut app) = app();
    for i in 0..14 {
        add(&mut app, &format!("Task {i:02}"), TaskKind::Task, None, 60);
    }
    press(&mut app, 't');
    let mut terminal = Terminal::new(TestBackend::new(64, 36)).unwrap();
    for index in [0, 11, 13] {
        app.task_index = index;
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("1–14 of 14"));
        for i in 0..14 {
            let y = 3 + i * 2;
            let row: String = (0..64).map(|x| buffer[(x, y)].symbol()).collect();
            assert!(row.contains(&format!("Task {i:02}")));
            for line in y..y + 2 {
                assert_eq!(
                    buffer[(2, line)].bg,
                    if usize::from(i) == index {
                        Color::Indexed(237)
                    } else {
                        Color::Reset
                    }
                );
            }
        }
    }
}

#[test]
fn spreadsheet_uses_available_height_with_breathing_room_and_scrolls_after_resize() {
    let (_dir, mut app) = app();
    for i in 0..45 {
        add(&mut app, &format!("Task {i:02}"), TaskKind::Task, None, 90);
    }
    app.store.save().unwrap();
    press(&mut app, 't');
    let mut terminal = Terminal::new(TestBackend::new(140, 80)).unwrap();
    let sizes = [(44, 20), (80, 28), (140, 45), (44, 20)]
        .into_iter()
        .chain((20..=80).rev().map(|height| (136, height)));
    for (width, height) in sizes {
        press(&mut app, 'G');
        terminal.backend_mut().resize(width, height);
        terminal.resize(Rect::new(0, 0, width, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let task_lines: Vec<_> = (3..height)
            .filter(|&y| {
                let text: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
                text.contains("Task ")
            })
            .collect();
        let row_height = ((height - 4) / 12).clamp(1, 2);
        let slots = (height - 4) / row_height;
        assert_eq!(task_lines.len(), usize::from(slots));
        for (row, &y) in task_lines.iter().enumerate() {
            assert_eq!(y, 3 + row as u16 * row_height);
        }
        assert!(
            task_lines
                .windows(2)
                .all(|pair| pair[1] - pair[0] == row_height)
        );
        // Rules stop at the last whole row. Extra space never becomes taller
        // rows or stale grid lines when resizing from a larger terminal.
        for y in 3 + slots * row_height..height {
            for x in 1..width - 1 {
                let cell = &buffer[(x, y)];
                assert_eq!(
                    cell.symbol(),
                    " ",
                    "stray glyph at ({x}, {y}), height {height}"
                );
                assert_eq!(cell.bg, Color::Reset);
                assert!(!cell.modifier.contains(Modifier::UNDERLINED));
            }
        }
        let last = *task_lines.last().unwrap();
        let text: String = (0..width).map(|x| buffer[(x, last)].symbol()).collect();
        assert!(text.contains("Task 44"));
        for y in last..last + row_height {
            assert_eq!(buffer[(2, y)].bg, Color::Indexed(237));
        }
        let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains(&format!("{}–45 of 45", 46 - slots)));
        // Stepping through the viewport edge scrolls without hiding selection.
        press(&mut app, 'g');
        press(&mut app, 'g');
        for _ in 0..slots {
            press(&mut app, 'j');
        }
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains(&format!("2–{} of 45", slots + 1)));
        let selected: String = (0..width).map(|x| buffer[(x, last)].symbol()).collect();
        assert!(selected.contains(&format!("Task {slots:02}")));
        assert!(!app.store.has_unsaved_changes());
    }
}
