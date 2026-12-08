use callen::{
    app::{App, Effect, Mode},
    config::Config,
    form::{Form, Submission},
    model::Time,
    storage::Store,
    text_input::{EditMode, Editor},
    ui,
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, style::Color};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}
fn type_text(editor: &mut Editor, value: &mut String, text: &str) {
    for c in text.chars() {
        editor.input(value, key(KeyCode::Char(c)));
    }
}
fn normal(value: &str) -> (Editor, String) {
    let mut editor = Editor::default();
    let mut text = String::new();
    type_text(&mut editor, &mut text, value);
    assert!(!editor.escape(&text));
    (editor, text)
}
fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 9, 21).unwrap()
}
fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_owned()).unwrap();
    (dir, App::new(store, Config::default(), date()))
}
fn send(app: &mut App, text: &str) {
    for c in text.chars() {
        app.handle(key(KeyCode::Char(c))).unwrap();
    }
}

#[test]
fn insert_edits_at_cursor_and_undo_groups_a_session() {
    let (mut editor, mut text) = normal("hello world");
    type_text(&mut editor, &mut text, "0wiwide ");
    assert_eq!(text, "hello wide world");
    editor.input(&mut text, key(KeyCode::Left));
    editor.input(&mut text, key(KeyCode::Backspace));
    assert_eq!(text, "hello wid world");
    editor.escape(&text);
    type_text(&mut editor, &mut text, "u");
    assert_eq!(text, "hello world");
    editor.input(&mut text, ctrl('r'));
    assert_eq!(text, "hello wid world");
}

#[test]
fn vim_motions_distinguish_words_punctuation_and_wide_words() {
    let (mut editor, mut text) = normal("  one-two three!");
    for (motion, expected) in [
        ("0", 0),
        ("^", 2),
        ("w", 5),
        ("w", 6),
        ("b", 5),
        ("0W", 2),
        ("W", 10),
        ("B", 2),
        ("e", 4),
        ("E", 8),
        ("$", 15),
        ("0ll", 2),
    ] {
        type_text(&mut editor, &mut text, motion);
        assert_eq!(editor.cursor(&text), expected, "{motion}");
    }
}

#[test]
fn delete_change_yank_and_counts_compose_with_motions() {
    let (mut editor, mut text) = normal("one two three four five");
    type_text(&mut editor, &mut text, "02dw");
    assert_eq!(text, "three four five");
    type_text(&mut editor, &mut text, "u0d2w");
    assert_eq!(text, "three four five");
    type_text(&mut editor, &mut text, "0cwTHREE");
    editor.escape(&text);
    assert_eq!(text, "THREE four five");
    type_text(&mut editor, &mut text, "u");
    assert_eq!(text, "three four five");
    type_text(&mut editor, &mut text, "0yw$P");
    assert_eq!(text, "three four fivthree e");
    type_text(&mut editor, &mut text, "udd");
    assert!(text.is_empty());
    type_text(&mut editor, &mut text, "p");
    assert_eq!(text, "three four five");
}

#[test]
fn line_changes_replace_and_visual_selection_are_undoable() {
    let (mut editor, mut text) = normal("alpha beta");
    type_text(&mut editor, &mut text, "0wCgamma");
    editor.escape(&text);
    assert_eq!(text, "alpha gamma");
    type_text(&mut editor, &mut text, "u0rA");
    assert_eq!(text, "Alpha beta");
    type_text(&mut editor, &mut text, "0vellld");
    assert_eq!(text, "ta");
    type_text(&mut editor, &mut text, "uVcclean");
    editor.escape(&text);
    assert_eq!(text, "clean");
    type_text(&mut editor, &mut text, "u");
    assert_eq!(text, "Alpha beta");
}

#[test]
fn empty_and_unicode_fields_use_whole_graphemes() {
    let (mut editor, mut text) = normal("e\u{301}界👩‍💻!");
    assert_eq!(editor.cursor(&text), 3);
    type_text(&mut editor, &mut text, "0x");
    assert_eq!(text, "界👩‍💻!");
    type_text(&mut editor, &mut text, "lx");
    assert_eq!(text, "界!");
    type_text(&mut editor, &mut text, "u0av");
    assert_eq!(text, "界v👩‍💻!");
    editor.input(&mut text, key(KeyCode::Delete));
    assert_eq!(text, "界v!");
    editor.escape(&text);
    type_text(&mut editor, &mut text, "dd0wbe$xh");
    assert!(text.is_empty());
    assert_eq!(editor.cursor(&text), 0);
    type_text(&mut editor, &mut text, "A界");
    assert_eq!(text, "界");
    editor.input(&mut text, key(KeyCode::Backspace));
    assert!(text.is_empty());
}

#[test]
fn change_word_and_delete_right_handle_single_character_words_and_line_ends() {
    let (mut editor, mut text) = normal("a b");
    type_text(&mut editor, &mut text, "0cwA");
    editor.escape(&text);
    assert_eq!(text, "A b");
    type_text(&mut editor, &mut text, "$dl");
    assert_eq!(text, "A ");
    type_text(&mut editor, &mut text, "u0c2wX");
    editor.escape(&text);
    assert_eq!(text, "X");
    type_text(&mut editor, &mut text, "u");
    assert_eq!(text, "A b");
}

#[test]
fn escape_cancels_pending_operations_and_visual_or_replace_before_dismissing() {
    let (mut editor, mut text) = normal("keep me");
    for pending in ["d", "12", "v", "r"] {
        type_text(&mut editor, &mut text, pending);
        assert!(!editor.escape(&text), "{pending}");
        assert_eq!(editor.mode, EditMode::Normal);
        assert_eq!(text, "keep me");
    }
    type_text(&mut editor, &mut text, "r");
    editor.input(&mut text, key(KeyCode::Left));
    assert_eq!(text, "keep me");
    assert_eq!(editor.mode, EditMode::Normal);
    assert!(editor.escape(&text));
}

#[test]
fn insert_shortcuts_and_redo_invalidation_work_at_the_cursor() {
    let (mut editor, mut text) = normal("one two three");
    type_text(&mut editor, &mut text, "0wwi");
    editor.input(&mut text, ctrl('w'));
    assert_eq!(text, "one three");
    editor.input(&mut text, ctrl('k'));
    assert_eq!(text, "one ");
    editor.escape(&text);
    type_text(&mut editor, &mut text, "u");
    assert_eq!(text, "one two three");
    type_text(&mut editor, &mut text, "0x");
    editor.input(&mut text, ctrl('r'));
    assert_eq!(text, "ne two three");
}

#[test]
fn every_prompt_uses_insert_then_normal_then_cancel() {
    for form in [
        Form::search(),
        Form::command(),
        Form::go_to_date(),
        Form::task(date()),
        Form::event(date(), Time(420), None),
    ] {
        let (_dir, mut app) = app();
        app.mode = Mode::Form(form);
        send(&mut app, "abc");
        app.handle(key(KeyCode::Esc)).unwrap();
        assert!(matches!(&app.mode, Mode::Form(form) if form.editor.mode == EditMode::Normal));
        send(&mut app, "0x");
        assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "bc"));
        app.handle(ctrl('[')).unwrap();
        assert!(matches!(app.mode, Mode::Browse));
        assert!(app.store.events.is_empty());
        assert!(app.store.tasks.is_empty());
    }
}

#[test]
fn switching_fields_preserves_cursor_history_and_shares_yanks() {
    let mut form = Form::event(date(), Time(420), None);
    for c in "hello".chars() {
        form.input(key(KeyCode::Char(c)));
    }
    form.escape();
    for c in "0yy".chars() {
        form.input(key(KeyCode::Char(c)));
    }
    form.input(key(KeyCode::Tab));
    assert_eq!(form.editor.mode, EditMode::Normal);
    for _ in 0..3 {
        form.input(key(KeyCode::Char('j')));
    }
    assert_eq!(form.active, 4);
    form.input(key(KeyCode::Char('p')));
    assert_eq!(form.fields[4].value, "hello");
    form.input(key(KeyCode::Char('u')));
    assert!(form.fields[4].value.is_empty());
    for _ in 0..4 {
        form.input(key(KeyCode::Char('k')));
    }
    assert_eq!(form.active, 0);
    assert_eq!(form.editor.cursor(&form.fields[0].value), 0);
    form.input(key(KeyCode::Char('u')));
    assert!(form.fields[0].value.is_empty());
}

#[test]
fn normal_edit_undo_never_changes_calendar_history_and_ctrl_c_still_quits() {
    let (_dir, mut app) = app();
    send(&mut app, "aaabc");
    app.handle(key(KeyCode::Esc)).unwrap();
    send(&mut app, "xu");
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "abc"));
    assert!(app.store.events.is_empty());
    assert_eq!(app.handle(ctrl('c')).unwrap(), Effect::Quit);
}

#[test]
fn event_colors_accept_all_ten_indices_and_reject_invalid_input() {
    let mut form = Form::event(date(), Time(420), None);
    form.fields[0].value = "Color".into();
    for color in 0..10 {
        form.fields[7].value = color.to_string();
        let Submission::Event(doc) = form.submit().unwrap() else {
            panic!()
        };
        assert_eq!(doc.facts.color, color);
    }
    for invalid in ["", "-1", "10", "256", "red", "1.0"] {
        form.fields[7].value = invalid.into();
        assert!(form.submit().err().unwrap().to_string().contains("Color"));
    }
}

#[test]
fn event_color_is_stable_in_a_draft_and_persists_through_save_reload() {
    let (dir, mut app) = app();
    send(&mut app, "aaColored");
    let Mode::Form(form) = &app.mode else {
        panic!()
    };
    let Submission::Event(first) = form.submit().unwrap() else {
        panic!()
    };
    let Submission::Event(second) = form.submit().unwrap() else {
        panic!()
    };
    assert_eq!(first.facts.color, second.facts.color);
    for _ in 0..7 {
        app.handle(key(KeyCode::Tab)).unwrap();
    }
    app.handle(ctrl('u')).unwrap();
    send(&mut app, "10");
    app.handle(key(KeyCode::Enter)).unwrap();
    assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_some()));
    assert!(app.store.events.is_empty());
    app.handle(ctrl('u')).unwrap();
    send(&mut app, "2");
    app.handle(key(KeyCode::Enter)).unwrap();
    assert_eq!(app.store.events[0].facts().color, 2);
    assert_eq!(
        std::fs::read_dir(dir.path().join("events"))
            .unwrap()
            .count(),
        0
    );
    app.store.save().unwrap();
    assert_eq!(
        Store::open(dir.path().to_owned()).unwrap().events[0]
            .facts()
            .color,
        2
    );
    send(&mut app, "u");
    assert!(app.store.events.is_empty());
}

#[test]
fn inputs_scroll_to_the_cursor_show_modes_and_color_swatches() {
    for (width, height) in [(44, 20), (100, 28)] {
        let (_dir, mut app) = app();
        app.fit_width(width);
        send(
            &mut app,
            "aa界e\u{301}👩‍💻abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz",
        );
        app.handle(key(KeyCode::Esc)).unwrap();
        send(&mut app, "0");
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        let position = terminal.get_cursor_position().unwrap();
        assert_eq!(
            terminal.backend().buffer()[(position.x, position.y)].symbol(),
            "界"
        );
        let contents: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(contents.contains("NORMAL"));
        // Reach the color field without changing the current input mode.
        let Mode::Form(form) = &mut app.mode else {
            panic!()
        };
        while form.active != 7 {
            form.input(key(KeyCode::Tab));
        }
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        for color in [
            Color::Rgb(157, 96, 54),
            Color::Rgb(105, 80, 59),
            Color::Rgb(178, 59, 43),
        ] {
            assert!(
                terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .any(|cell| cell.bg == color)
            );
        }
    }
}
