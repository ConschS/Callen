//! Clipboard integration is deterministic and never touches the user's clipboard.
use std::{cell::RefCell, rc::Rc};

use anyhow::{Result, bail};
use callen::{
    app::{App, Mode},
    clipboard::Clipboard,
    config::Config,
    form::Form,
    model::Time,
    storage::Store,
    text_input::{EditMode, Editor},
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Default)]
struct State {
    text: String,
    reads: usize,
    writes: Vec<String>,
    fail_read: bool,
    fail_write: bool,
}
#[derive(Clone, Default)]
struct FakeClipboard(Rc<RefCell<State>>);
impl Clipboard for FakeClipboard {
    fn get_text(&mut self) -> Result<String> {
        let mut state = self.0.borrow_mut();
        state.reads += 1;
        if state.fail_read {
            bail!("clipboard unavailable");
        }
        Ok(state.text.clone())
    }
    fn set_text(&mut self, text: String) -> Result<()> {
        let mut state = self.0.borrow_mut();
        if state.fail_write {
            bail!("clipboard unavailable");
        }
        state.writes.push(text.clone());
        state.text = text;
        Ok(())
    }
}
fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn type_keys(editor: &mut Editor, value: &mut String, keys: &str, clipboard: &mut dyn Clipboard) {
    for ch in keys.chars() {
        editor
            .input_with_clipboard(value, key(KeyCode::Char(ch)), clipboard)
            .unwrap();
    }
}
fn normal(text: &str) -> (Editor, String) {
    let mut editor = Editor::default();
    let text = text.to_owned();
    editor.escape(&text);
    (editor, text)
}
fn app(clipboard: FakeClipboard) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().into()).unwrap();
    let mut app = App::new(
        store,
        Config::default(),
        NaiveDate::from_ymd_opt(2026, 10, 12).unwrap(),
    );
    app.clipboard = Box::new(clipboard);
    (dir, app)
}
fn send(app: &mut App, text: &str) {
    for ch in text.chars() {
        app.handle(key(KeyCode::Char(ch))).unwrap();
    }
}

#[test]
fn paste_reads_the_current_external_clipboard_on_every_p_or_capital_p() {
    let mut clipboard = FakeClipboard::default();
    clipboard.0.borrow_mut().text = "first".into();
    let (mut editor, mut text) = normal("AB");
    type_keys(&mut editor, &mut text, "0p", &mut clipboard);
    assert_eq!(text, "AfirstB");
    clipboard.0.borrow_mut().text = "second".into();
    type_keys(&mut editor, &mut text, "0P", &mut clipboard);
    assert_eq!(text, "secondAfirstB");
    assert_eq!(clipboard.0.borrow().reads, 2);
    assert!(clipboard.0.borrow().writes.is_empty());
    type_keys(&mut editor, &mut text, "uu", &mut clipboard);
    assert_eq!(text, "AB");
    editor.input(
        &mut text,
        KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
    );
    assert_eq!(text, "AfirstB");
    assert_eq!(
        clipboard.0.borrow().reads,
        2,
        "redo must not re-read clipboard"
    );
}

#[test]
fn yanks_export_exact_unicode_text_including_repeated_yanks() {
    let mut clipboard = FakeClipboard::default();
    let (mut editor, mut text) = normal("e\u{301}界👩‍💻 two");
    type_keys(&mut editor, &mut text, "0yy", &mut clipboard);
    assert_eq!(clipboard.0.borrow().text, text);
    clipboard.0.borrow_mut().text = "copied in another app".into();
    type_keys(&mut editor, &mut text, "yy", &mut clipboard);
    assert_eq!(clipboard.0.borrow().writes.len(), 2);
    assert_eq!(clipboard.0.borrow().text, text);
    type_keys(&mut editor, &mut text, "$yiw", &mut clipboard);
    assert_eq!(clipboard.0.borrow().text, "two");
    type_keys(&mut editor, &mut text, "0vlly", &mut clipboard);
    assert_eq!(clipboard.0.borrow().text, "e\u{301}界👩‍💻");
    assert_eq!(text, "e\u{301}界👩‍💻 two", "yank must not modify text");
    assert_eq!(editor.mode, EditMode::Normal);
}

#[test]
fn deleting_or_changing_text_does_not_overwrite_an_external_title() {
    let mut clipboard = FakeClipboard::default();
    clipboard.0.borrow_mut().text = "External title".into();
    let (mut editor, mut text) = normal("old title");
    type_keys(&mut editor, &mut text, "ddP", &mut clipboard);
    assert_eq!(text, "External title");
    assert!(clipboard.0.borrow().writes.is_empty());
    type_keys(&mut editor, &mut text, "0ciwNew", &mut clipboard);
    editor.escape(&text);
    assert_eq!(clipboard.0.borrow().text, "External title");
}

#[test]
fn counted_and_visual_paste_are_single_undoable_changes() {
    let mut clipboard = FakeClipboard::default();
    clipboard.0.borrow_mut().text = "界👩‍💻".into();
    let (mut editor, mut text) = normal("old title");
    type_keys(&mut editor, &mut text, "03P", &mut clipboard);
    assert_eq!(text, "界👩‍💻界👩‍💻界👩‍💻old title");
    assert_eq!(editor.cursor(&text), 5);
    type_keys(&mut editor, &mut text, "u0viwP", &mut clipboard);
    assert_eq!(text, "界👩‍💻 title");
    assert_eq!(editor.mode, EditMode::Normal);
    type_keys(&mut editor, &mut text, "u", &mut clipboard);
    assert_eq!(text, "old title");
    assert!(clipboard.0.borrow().writes.is_empty());
}

#[test]
fn clipboard_text_is_single_line_data_not_key_commands() {
    let clipboard = FakeClipboard::default();
    clipboard.0.borrow_mut().text = "外部\r\nTitle\t👩‍💻\r:w\nZZ\u{1b}\u{7}".into();
    let (dir, mut app) = app(clipboard);
    send(&mut app, "aa");
    app.handle(key(KeyCode::Esc)).unwrap();
    send(&mut app, "P");
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "外部 Title 👩‍💻 :w ZZ"));
    assert!(app.store.events.is_empty());
    assert!(!app.store.has_unsaved_changes());
    app.handle(key(KeyCode::Enter)).unwrap();
    assert_eq!(app.store.events[0].facts().title, "外部 Title 👩‍💻 :w ZZ");
    assert_eq!(Store::open(dir.path().into()).unwrap().events.len(), 0);
    app.store.save().unwrap();
    assert_eq!(
        Store::open(dir.path().into()).unwrap().events[0]
            .facts()
            .title,
        "外部 Title 👩‍💻 :w ZZ"
    );
}

#[test]
fn clipboard_is_shared_between_fields_and_separate_prompts() {
    let clipboard = FakeClipboard::default();
    let (_dir, mut app) = app(clipboard.clone());
    send(&mut app, "aaShared title");
    app.handle(key(KeyCode::Esc)).unwrap();
    send(&mut app, "yy");
    assert_eq!(clipboard.0.borrow().text, "Shared title");
    for _ in 0..4 {
        app.handle(key(KeyCode::Tab)).unwrap();
    }
    send(&mut app, "P");
    assert!(
        matches!(&app.mode, Mode::Form(form) if form.active == 4 && form.fields[4].value == "Shared title")
    );
    app.handle(key(KeyCode::Esc)).unwrap();
    send(&mut app, "ta");
    app.handle(key(KeyCode::Esc)).unwrap();
    send(&mut app, "P");
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "Shared title"));
    assert!(app.store.events.is_empty());
    assert!(app.store.tasks.is_empty());
}

#[test]
fn clipboard_works_in_every_prompt_and_empty_or_failed_reads_never_use_stale_text() {
    let date = NaiveDate::from_ymd_opt(2026, 10, 12).unwrap();
    for form in [
        Form::search(),
        Form::command(),
        Form::go_to_date(),
        Form::task(date),
        Form::event(date, Time(420), None),
    ] {
        let clipboard = FakeClipboard::default();
        clipboard.0.borrow_mut().text = "external".into();
        let (_dir, mut app) = app(clipboard.clone());
        app.mode = Mode::Form(form);
        app.handle(key(KeyCode::Esc)).unwrap();
        send(&mut app, "Pyy");
        assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "external"));
        clipboard.0.borrow_mut().fail_read = true;
        send(&mut app, "P");
        assert!(
            matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "external" && form.error.as_ref().unwrap().contains("Paste failed"))
        );
        clipboard.0.borrow_mut().fail_read = false;
        clipboard.0.borrow_mut().text.clear();
        send(&mut app, "P");
        assert!(
            matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "external" && form.error.is_none())
        );
    }
}

#[test]
fn failed_writes_are_visible_and_do_not_modify_or_trap_the_form() {
    let clipboard = FakeClipboard::default();
    clipboard.0.borrow_mut().fail_write = true;
    let (_dir, mut app) = app(clipboard.clone());
    send(&mut app, "aaKeep me");
    app.handle(key(KeyCode::Esc)).unwrap();
    send(&mut app, "yy");
    assert!(
        matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "Keep me" && form.error.as_ref().unwrap().contains("Yank failed"))
    );
    clipboard.0.borrow_mut().fail_write = false;
    send(&mut app, "0yiw");
    assert_eq!(clipboard.0.borrow().text, "Keep");
    assert!(matches!(&app.mode, Mode::Form(form) if form.error.is_none()));
}

#[test]
fn literal_p_and_pending_find_targets_do_not_access_the_clipboard() {
    let mut clipboard = FakeClipboard::default();
    let mut editor = Editor::default();
    let mut text = String::new();
    type_keys(&mut editor, &mut text, "pP apple", &mut clipboard);
    editor.escape(&text);
    type_keys(&mut editor, &mut text, "0fp", &mut clipboard);
    assert_eq!(editor.cursor(&text), 4);
    type_keys(&mut editor, &mut text, "0dfp", &mut clipboard);
    assert_eq!(text, "ple");
    assert_eq!(clipboard.0.borrow().reads, 0);
    assert!(clipboard.0.borrow().writes.is_empty());
}

#[test]
fn shifted_lowercase_p_pastes_before_the_cursor() {
    let mut clipboard = FakeClipboard::default();
    clipboard.0.borrow_mut().text = "new".into();
    let (mut editor, mut text) = normal("AB");
    editor
        .input_with_clipboard(
            &mut text,
            KeyEvent::new(KeyCode::Char('p'), KeyModifiers::SHIFT),
            &mut clipboard,
        )
        .unwrap();
    assert_eq!(text, "AnewB");
}
