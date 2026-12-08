use std::fs;

use callen::{
    app::{App, Effect, Mode, Screen},
    config::Config,
    form::Form,
    model::{Event, Task, TaskKind, Time},
    storage::{Document, Store},
    ui,
};
use chrono::{Days, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 12).unwrap()
}
fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    (dir, App::new(store, Config::default(), date()))
}
fn press(app: &mut App, key: char) {
    app.handle(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE))
        .unwrap();
}
fn enter(app: &mut App) {
    app.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))
        .unwrap();
}
fn index(app: &App, title: &str) -> usize {
    app.store
        .tasks
        .iter()
        .position(|task| task.facts().title == title)
        .unwrap()
}
fn add(app: &mut App, title: &str, kind: TaskKind, parent: Option<&str>, minutes: u32) {
    let parent = parent.map(|title| app.store.tasks[index(app, title)].parent_link());
    app.store
        .create_task(Document {
            facts: Task {
                title: title.into(),
                deadline: parent.is_none().then_some(date()),
                kind,
                parent,
                minutes,
                ..Default::default()
            },
            body: "\nNotes **stay here**.\n".into(),
        })
        .unwrap();
}
fn select(app: &mut App, title: &str) {
    app.screen = Screen::Tasks;
    let forest = app.store.task_forest();
    let mut ancestors = Vec::new();
    let mut parent = forest.parents[index(app, title)];
    while let Some(index) = parent {
        ancestors.push(index);
        parent = forest.parents[index];
    }
    for ancestor in ancestors.into_iter().rev() {
        if app.task_collapsed(ancestor) {
            app.task_index = app
                .task_rows()
                .iter()
                .position(|row| row.index == ancestor)
                .unwrap();
            press(app, 'l');
        }
    }
    app.task_index = app
        .task_rows()
        .iter()
        .position(|row| app.store.tasks[row.index].facts().title == title)
        .unwrap();
}
fn selected(app: &App) -> &str {
    &app.store.tasks[app.selected_task_index().unwrap()]
        .facts()
        .title
}
fn command(app: &mut App, text: &str) {
    let mut form = Form::command();
    form.fields[0].value = text.into();
    app.mode = Mode::Form(form);
    enter(app);
    assert!(matches!(app.mode, Mode::Browse));
}
fn event(app: &mut App, task: &str, start: u16, end: u16, rule: Option<&str>) {
    let link = app.store.tasks[index(app, task)].link();
    app.store
        .create_event(Document {
            facts: Event {
                title: "Work".into(),
                date: date(),
                start: Time(start),
                end: Time(end),
                task: Some(link),
                color: 2,
                rrule: rule.map(str::to_owned),
                repeat_end: None,
                skips: vec![],
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: "\nEvent notes.\n".into(),
        })
        .unwrap();
}

#[test]
fn nested_totals_count_steps_once_and_do_not_transfer_overallocation() {
    let (_dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Preparation", TaskKind::Group, Some("Launch"), 0);
    add(
        &mut app,
        "Research",
        TaskKind::Task,
        Some("Preparation"),
        120,
    );
    add(&mut app, "Writing", TaskKind::Task, Some("Launch"), 180);
    event(&mut app, "Research", 420, 600, None);
    let forest = app.store.task_forest();
    let summaries = forest.summaries(&app.store);
    let total = summaries[index(&app, "Launch")];
    assert_eq!(
        (total.minutes, total.allocated, total.unblocked, total.steps),
        (300, 180, 180, 2)
    );
    assert_eq!(
        app.store.allocated(&app.store.tasks[index(&app, "Launch")]),
        180
    );
    assert_eq!(summaries[index(&app, "Preparation")].unblocked, 0);
    select(&mut app, "Research");
    press(&mut app, 'x');
    let total = app.store.task_forest().summaries(&app.store)[index(&app, "Launch")];
    assert_eq!(
        (total.minutes, total.unblocked, total.completed_steps),
        (300, 180, 1)
    );
    assert!(!total.completed);
}

#[test]
fn inherited_deadlines_follow_ancestors_and_explicit_dates_stay_fixed() {
    let (dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Docs", TaskKind::Group, Some("Launch"), 0);
    add(&mut app, "Write", TaskKind::Task, Some("Docs"), 60);
    add(&mut app, "Review", TaskKind::Task, Some("Docs"), 30);
    let review = app.store.tasks[index(&app, "Review")].clone();
    let mut document = review.document.clone();
    document.facts.deadline = Some(date() - Days::new(1));
    app.store.update_task(&review.path, document).unwrap();
    let root = app.store.tasks[index(&app, "Launch")].clone();
    let mut document = root.document.clone();
    document.facts.deadline = Some(date() + Days::new(10));
    app.store.update_task(&root.path, document).unwrap();
    let forest = app.store.task_forest();
    assert_eq!(
        forest.deadlines[index(&app, "Write")],
        Some(date() + Days::new(10))
    );
    assert_eq!(
        forest.deadlines[index(&app, "Review")],
        Some(date() - Days::new(1))
    );
    assert!(
        app.store.tasks[index(&app, "Write")]
            .facts()
            .deadline
            .is_none()
    );
    app.store.save().unwrap();
    let reopened = Store::open(dir.path().into()).unwrap();
    let forest = reopened.task_forest();
    let write = reopened
        .tasks
        .iter()
        .position(|task| task.facts().title == "Write")
        .unwrap();
    assert_eq!(forest.deadlines[write], Some(date() + Days::new(10)));
}

#[test]
fn create_nested_groups_and_steps_with_forms_then_carry_only_a_step() {
    let (dir, mut app) = app();
    app.screen = Screen::Tasks;
    press(&mut app, 'a');
    let Mode::Form(form) = &mut app.mode else {
        panic!()
    };
    form.fields[0].value = "Launch".into();
    form.fields[4].value = "group".into();
    enter(&mut app);
    press(&mut app, 's');
    let Mode::Form(form) = &mut app.mode else {
        panic!()
    };
    assert!(form.fields[1].value.is_empty());
    form.fields[0].value = "Docs".into();
    form.fields[4].value = "group".into();
    enter(&mut app);
    assert_eq!(selected(&app), "Docs");
    press(&mut app, 's');
    let Mode::Form(form) = &mut app.mode else {
        panic!()
    };
    form.fields[0].value = "Write".into();
    form.fields[2].value = "2h".into();
    enter(&mut app);
    assert_eq!(selected(&app), "Write");
    assert!(!dir.path().join("tasks/Write.md").exists());
    press(&mut app, 'A');
    assert_eq!(app.screen, Screen::Calendar);
    assert!(matches!(
        app.mode,
        Mode::Schedule {
            start: Time(420),
            end: Time(540),
            sizing: false
        }
    ));
    enter(&mut app);
    assert_eq!(
        app.store.events[0].facts().task,
        Some(app.store.tasks[index(&app, "Write")].link())
    );
    assert!(app.carried_task.is_none());
    select(&mut app, "Launch");
    press(&mut app, 'A');
    assert_eq!(app.screen, Screen::Tasks);
    assert!(app.carried_task.is_none());
    assert!(app.message.take().unwrap().contains("subtask"));
    command(&mut app, "w");
    assert!(dir.path().join("tasks/Write.md").exists());
    let reopened = Store::open(dir.path().into()).unwrap();
    assert_eq!(reopened.tasks.len(), 3);
    assert_eq!(reopened.events.len(), 1);
}

#[test]
fn visible_tree_navigation_and_search_reveal_collapsed_ancestors() {
    let (_dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Docs", TaskKind::Group, Some("Launch"), 0);
    add(&mut app, "Write", TaskKind::Task, Some("Docs"), 60);
    add(&mut app, "Other", TaskKind::Task, None, 30);
    select(&mut app, "Launch");
    press(&mut app, 'h');
    assert_eq!(app.task_rows().len(), 2);
    press(&mut app, 'G');
    assert_eq!(selected(&app), "Other");
    press(&mut app, 'g');
    press(&mut app, 'g');
    assert_eq!(selected(&app), "Launch");
    press(&mut app, 'l');
    assert_eq!(selected(&app), "Launch");
    assert_eq!(app.task_rows().len(), 3);
    press(&mut app, 'l');
    assert_eq!(app.task_rows().len(), 2);
    press(&mut app, 'l');
    press(&mut app, 'j');
    assert_eq!(selected(&app), "Docs");
    press(&mut app, 'l');
    press(&mut app, 'j');
    assert_eq!(selected(&app), "Write");
    press(&mut app, 'h');
    assert_eq!(selected(&app), "Docs");
    press(&mut app, 'h');
    assert_eq!(app.task_rows().len(), 3);
    press(&mut app, 'h');
    assert_eq!(selected(&app), "Launch");
    press(&mut app, 'h');
    assert_eq!(app.task_rows().len(), 2);
    press(&mut app, '/');
    let Mode::Form(form) = &mut app.mode else {
        panic!()
    };
    form.fields[0].value = "write".into();
    enter(&mut app);
    assert_eq!(selected(&app), "Write");
    assert_eq!(
        app.task_rows()
            .iter()
            .map(|row| row.depth)
            .collect::<Vec<_>>(),
        vec![0, 1, 2, 0]
    );
    let path = app.store.tasks[index(&app, "Write")].path.clone();
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE))
            .unwrap(),
        Effect::Edit(path)
    );
}

#[test]
fn completion_hides_finished_rows_keeps_estimates_and_blocks_and_is_undoable() {
    let (dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Write", TaskKind::Task, Some("Launch"), 120);
    add(&mut app, "Empty", TaskKind::Group, None, 0);
    event(&mut app, "Write", 420, 450, None);
    app.store.save().unwrap();
    app.store.clear_history();
    let task_path = app.store.tasks[index(&app, "Write")].path.clone();
    let original = fs::read_to_string(&task_path).unwrap();
    let event_path = app.store.events[0].path.clone();
    let original_event = app.store.raw(&event_path).unwrap();
    select(&mut app, "Write");
    press(&mut app, 'x');
    assert_eq!(app.task_rows().len(), 1);
    assert_eq!(selected(&app), "Empty");
    let summary = app.store.task_forest().summaries(&app.store)[index(&app, "Launch")];
    assert_eq!(
        (summary.minutes, summary.unblocked, summary.completed),
        (120, 0, true)
    );
    assert_eq!(fs::read_to_string(&task_path).unwrap(), original);
    assert_eq!(app.store.raw(&event_path).unwrap(), original_event);
    press(&mut app, 'u');
    assert!(!app.store.tasks[index(&app, "Write")].facts().completed);
    assert_eq!(app.store.raw(&task_path).unwrap(), original);
    select(&mut app, "Write");
    press(&mut app, 'x');
    command(&mut app, "set show-completed true");
    assert_eq!(app.task_rows().len(), 3);
    select(&mut app, "Write");
    press(&mut app, 'x');
    assert_eq!(selected(&app), "Write");
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[index(&app, "Launch")].unblocked,
        90
    );
    command(&mut app, "w");
    let reopened = Store::open(dir.path().into()).unwrap();
    assert!(reopened.current_config().unwrap().show_completed);
    assert_eq!(fs::read_to_string(event_path).unwrap(), original_event);
}

#[test]
fn hierarchy_rejects_cycles_invalid_kinds_and_group_event_links_without_mutation() {
    let (_dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Docs", TaskKind::Group, Some("Launch"), 0);
    add(&mut app, "Write", TaskKind::Task, Some("Docs"), 60);
    let root = app.store.tasks[index(&app, "Launch")].clone();
    let original = app.store.raw(&root.path).unwrap();
    for parent in [
        root.parent_link(),
        app.store.tasks[index(&app, "Docs")].parent_link(),
        app.store.tasks[index(&app, "Write")].parent_link(),
        "../outside.md".into(),
    ] {
        let mut doc = root.document.clone();
        doc.facts.parent = Some(parent);
        assert!(app.store.update_task(&root.path, doc).is_err());
        assert_eq!(app.store.raw(&root.path).unwrap(), original);
    }
    let mut doc = root.document.clone();
    doc.facts.minutes = 60;
    assert!(app.store.update_task(&root.path, doc).is_err());
    let mut doc = root.document.clone();
    doc.facts.completed = true;
    assert!(app.store.update_task(&root.path, doc).is_err());
    assert!(
        app.store
            .editor_finished(&root.path, original.clone(), None)
            .is_err()
    );
    event(&mut app, "Write", 420, 480, None);
    let event = app.store.events[0].clone();
    let mut doc = event.document.clone();
    doc.facts.task = Some(root.link());
    assert!(app.store.update_event(&event.path, doc).is_err());
    let leaf = app.store.tasks[index(&app, "Write")].clone();
    let mut doc = leaf.document.clone();
    doc.facts.kind = TaskKind::Group;
    doc.facts.minutes = 0;
    assert!(app.store.update_task(&leaf.path, doc).is_err());
    assert_eq!(app.store.tasks.len(), 3);
}

#[test]
fn missing_parent_keeps_synced_children_visible_with_unknown_inherited_deadline() {
    let (dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Write", TaskKind::Task, Some("Launch"), 60);
    app.store.save().unwrap();
    let root = app.store.tasks[index(&app, "Launch")].path.clone();
    fs::remove_file(&root).unwrap();
    app.store.reload().unwrap();
    let forest = app.store.task_forest();
    assert_eq!(forest.roots, vec![0]);
    assert!(forest.orphans[0]);
    assert_eq!(forest.deadlines[0], None);
    assert_eq!(app.task_rows().len(), 1);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    app.screen = Screen::Tasks;
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(text.contains("! Write"));
    assert!(text.contains('?'));
    let reopened = Store::open(dir.path().into()).unwrap();
    assert_eq!(reopened.tasks.len(), 1);
}

#[test]
fn friendly_parent_editor_reparents_without_renaming_or_relinking_events() {
    let (dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Other", TaskKind::Group, None, 0);
    add(&mut app, "Write", TaskKind::Task, Some("Launch"), 60);
    event(&mut app, "Write", 420, 450, None);
    app.store.save().unwrap();
    app.store.clear_history();
    let task = app.store.tasks[index(&app, "Write")].clone();
    let original = app.store.raw(&task.path).unwrap();
    let friendly = app.store.editor_text(&task.path).unwrap();
    assert!(friendly.contains("parent: Launch"));
    let revision = app.store.revision();
    app.store
        .editor_finished(&task.path, original.clone(), Some(friendly.clone()))
        .unwrap();
    assert_eq!(app.store.revision(), revision);
    let event_raw = app.store.raw(&app.store.events[0].path).unwrap();
    select(&mut app, "Other");
    press(&mut app, 'h');
    select(&mut app, "Write");
    press(&mut app, 'o');
    app.store
        .editor_finished(
            &task.path,
            original.clone(),
            Some(friendly.replace("parent: Launch", "parent: Other")),
        )
        .unwrap();
    app.normalize();
    assert_eq!(selected(&app), "Write");
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[index(&app, "Other")].unblocked,
        30
    );
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[index(&app, "Launch")].minutes,
        0
    );
    assert_eq!(app.store.raw(&app.store.events[0].path).unwrap(), event_raw);
    assert_eq!(fs::read_to_string(&task.path).unwrap(), original);
    command(&mut app, "w");
    assert!(task.path.exists());
    let reopened = Store::open(dir.path().into()).unwrap();
    assert_eq!(reopened.events[0].facts().task, Some(task.link()));
    press(&mut app, 'u');
    assert_eq!(app.store.raw(&task.path).unwrap(), original);
}

#[test]
fn finite_recurrence_and_occurrence_edits_update_parent_totals() {
    let (_dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Write", TaskKind::Task, Some("Launch"), 240);
    event(&mut app, "Write", 420, 480, Some("FREQ=DAILY;COUNT=3"));
    let root_index = index(&app, "Launch");
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[root_index].unblocked,
        60
    );
    app.time = Time(465);
    press(&mut app, ' ');
    press(&mut app, 'l');
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[root_index].unblocked,
        45
    );
    app.handle(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
        .unwrap();
    press(&mut app, 'd');
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[root_index].unblocked,
        120
    );
    press(&mut app, 'u');
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[root_index].unblocked,
        45
    );
}

#[test]
fn completed_records_and_setting_follow_save_discard_and_exact_undo() {
    let (dir, mut app) = app();
    // Existing format has no new metadata and must not be rewritten on load.
    let path = dir.path().join("tasks/Legacy.md");
    let original =
        "---\ntitle: Legacy\ndeadline: 2026-10-12\nminutes: 60\nowner: me\n---\n\nOld notes.\n";
    fs::write(&path, original).unwrap();
    app.store.reload().unwrap();
    select(&mut app, "Legacy");
    press(&mut app, 'x');
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    assert!(
        !Store::open(dir.path().into()).unwrap().tasks[0]
            .facts()
            .completed
    );
    press(&mut app, 'u');
    assert_eq!(app.store.raw(&path).unwrap(), original);
    select(&mut app, "Legacy");
    press(&mut app, 'x');
    command(&mut app, "set show-completed true");
    command(&mut app, "w");
    let reopened = Store::open(dir.path().into()).unwrap();
    assert!(reopened.tasks[0].facts().completed);
    assert!(reopened.current_config().unwrap().show_completed);
    assert_eq!(reopened.tasks[0].document.body, "\nOld notes.\n");
    press(&mut app, 'u');
    assert!(!app.config.show_completed);
    press(&mut app, 'u');
    assert_eq!(app.store.raw(&path).unwrap(), original);
    command(&mut app, "w");
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn duplicate_group_names_use_project_paths_and_ambiguous_editor_changes_are_undoable() {
    let (_dir, mut app) = app();
    add(&mut app, "Project A", TaskKind::Group, None, 0);
    add(&mut app, "Project B", TaskKind::Group, None, 0);
    add(&mut app, "Other", TaskKind::Group, None, 0);
    add(&mut app, "Docs", TaskKind::Group, Some("Project A"), 0);
    let parent = app.store.tasks[index(&app, "Project B")].parent_link();
    app.store
        .create_task(Document {
            facts: Task {
                title: "Docs".into(),
                kind: TaskKind::Group,
                parent: Some(parent),
                ..Default::default()
            },
            body: String::new(),
        })
        .unwrap();
    add(&mut app, "Write", TaskKind::Task, Some("Other"), 60);
    let task = app.store.tasks[index(&app, "Write")].clone();
    let original = app.store.raw(&task.path).unwrap();
    let friendly = app.store.editor_text(&task.path).unwrap();
    assert!(
        app.store
            .editor_finished(
                &task.path,
                original.clone(),
                Some(friendly.replace("parent: Other", "parent: Docs"))
            )
            .is_err()
    );
    assert!(app.store.save().is_err());
    app.store.undo().unwrap();
    assert_eq!(app.store.raw(&task.path).unwrap(), original);
    app.store
        .editor_finished(
            &task.path,
            original,
            Some(friendly.replace("parent: Other", "parent: Project B / Docs")),
        )
        .unwrap();
    let forest = app.store.task_forest();
    let docs = forest.parents[index(&app, "Write")].unwrap();
    let project = forest.parents[docs].unwrap();
    assert_eq!(app.store.tasks[project].facts().title, "Project B");
    assert!(
        app.store
            .editor_text(&task.path)
            .unwrap()
            .contains("parent: Project B / Docs")
    );
    let before = app.store.raw(&task.path).unwrap();
    let friendly = app.store.editor_text(&task.path).unwrap();
    let revision = app.store.revision();
    app.store
        .editor_finished(&task.path, before.clone(), Some(friendly))
        .unwrap();
    assert_eq!(app.store.revision(), revision);
    assert_eq!(app.store.raw(&task.path).unwrap(), before);
}

#[test]
fn deleting_a_step_keeps_events_and_an_empty_group_and_undo_restores_its_budget() {
    let (_dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    add(&mut app, "Write", TaskKind::Task, Some("Launch"), 60);
    event(&mut app, "Write", 420, 450, None);
    let event_path = app.store.events[0].path.clone();
    let event_raw = app.store.raw(&event_path).unwrap();
    let task_path = app.store.tasks[index(&app, "Write")].path.clone();
    let original = app.store.raw(&task_path).unwrap();
    select(&mut app, "Write");
    press(&mut app, 'd');
    assert_eq!(app.store.tasks.len(), 1);
    assert_eq!(app.task_rows().len(), 1);
    assert_eq!(selected(&app), "Launch");
    let summary = app.store.task_forest().summaries(&app.store)[0];
    assert_eq!(summary.minutes, 0);
    assert!(!summary.completed);
    assert_eq!(app.store.raw(&event_path).unwrap(), event_raw);
    press(&mut app, 'u');
    assert_eq!(app.store.raw(&task_path).unwrap(), original);
    assert_eq!(
        app.store.task_forest().summaries(&app.store)[index(&app, "Launch")].unblocked,
        30
    );
}

#[test]
fn task_tree_rendering_scrolls_and_keeps_long_nested_titles_inside_the_title_column() {
    let (_dir, mut app) = app();
    add(&mut app, "Launch", TaskKind::Group, None, 0);
    for number in 0..10 {
        add(
            &mut app,
            &format!("Step {number:02} {}", "Z".repeat(120)),
            TaskKind::Task,
            Some("Launch"),
            60,
        );
    }
    select(&mut app, "Launch");
    press(&mut app, 'l');
    for (width, height) in [(44, 20), (80, 28), (140, 45)] {
        press(&mut app, 'G');
        assert_eq!(app.task_index, 10);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let buffer = terminal.backend().buffer();
        let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("Step 09"));
        assert!(text.contains("1–11 of 11"));
        for y in 0..height {
            for x in width / 2 + 1..width {
                assert_ne!(buffer[(x, y)].symbol(), "Z", "title escaped its column");
            }
        }
        press(&mut app, 'g');
        press(&mut app, 'g');
        press(&mut app, 'h');
        assert_eq!(app.task_rows().len(), 1);
        press(&mut app, 'G');
        assert_eq!(selected(&app), "Launch");
        press(&mut app, 'l');
    }
}
