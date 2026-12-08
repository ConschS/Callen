use callen::{
    app::{App, Mode},
    config::Config,
    form::Form,
    model::Time,
    storage::Store,
    text_input::{EditMode, Editor},
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}
fn type_keys(editor: &mut Editor, text: &mut String, keys: &str) {
    for c in keys.chars() {
        editor.input(text, key(c));
    }
}
fn normal(text: &str) -> (Editor, String) {
    let mut editor = Editor::default();
    let mut value = String::new();
    type_keys(&mut editor, &mut value, text);
    editor.escape(&value);
    (editor, value)
}

#[test]
fn inner_and_around_words_match_vim_whitespace_punctuation_and_counts() {
    for (text, keys, expected) in [
        ("one two three", "0wldiw", "one  three"),
        ("one two three", "0d2iw", "two three"),
        ("one two three", "0d3iw", " three"),
        ("one two three", "02daw", "three"),
        ("one two three four", "02d2aw", ""),
        ("one  two three", "03ldiw", "onetwo three"),
        ("one  two three", "03ldaw", "one three"),
        ("one two", "0wdaw", "one"),
        ("one two   ", "0wdaw", "one "),
        ("   one two", "0daw", " two"),
        ("a,b.c d", "02ldiw", "a,.c d"),
        ("a,b.c d", "02ldiW", " d"),
        ("a,b.c d", "02ldaW", "d"),
        ("e\u{301}界 two", "0ldiw", " two"),
    ] {
        let (mut editor, mut value) = normal(text);
        type_keys(&mut editor, &mut value, keys);
        assert_eq!(value, expected, "{text:?} {keys}");
        assert_eq!(editor.mode, EditMode::Normal);
        type_keys(&mut editor, &mut value, "u");
        assert_eq!(value, text, "each object deletion is one undo step");
    }
}

#[test]
fn change_and_yank_objects_share_the_same_ranges_and_change_is_one_undo() {
    let (mut editor, mut text) = normal("one two three");
    type_keys(&mut editor, &mut text, "0wlciwTWO");
    assert_eq!(text, "one TWO three");
    assert_eq!(editor.mode, EditMode::Insert);
    editor.escape(&text);
    type_keys(&mut editor, &mut text, "u");
    assert_eq!(text, "one two three");
    editor.input(
        &mut text,
        KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL),
    );
    assert_eq!(text, "one TWO three");
    type_keys(&mut editor, &mut text, "0wyiw$P");
    assert_eq!(text, "one TWO threTWOe");
}

#[test]
fn bracket_objects_support_nesting_counts_aliases_and_cursor_on_delimiters() {
    for (text, keys, expected) in [
        ("before (one) after", "0di(", "before () after"),
        ("before (one) after", "0da)", "before  after"),
        ("(a (b) c)", "05ldi(", "(a () c)"),
        ("(a (b) c)", "05l2di(", "()"),
        ("(a (b) c)", "05ld2ab", ""),
        ("[a [b] c]", "05ldi]", "[a [] c]"),
        ("{a {b} c}", "05ldiB", "{a {} c}"),
        ("<a <b> c>", "05ldi>", "<a <> c>"),
        ("(one)", "0dib", "()"),
        ("(one)", "$dib", "()"),
    ] {
        let (mut editor, mut value) = normal(text);
        type_keys(&mut editor, &mut value, keys);
        assert_eq!(value, expected, "{text:?} {keys}");
    }
}

#[test]
fn quote_objects_skip_escaped_delimiters_and_around_includes_whitespace() {
    for (text, keys, expected) in [
        ("a \"one\" b", "04ldi\"", "a \"\" b"),
        ("a \"one\" b", "04lda\"", "a b"),
        ("a \"one\"", "04lda\"", "a"),
        ("\"a\" \"b\"", "02di\"", " \"b\""),
        ("a \"x\\\"y\" b", "04ldi\"", "a \"\" b"),
        ("'one' 'two'", "0di'", "'' 'two'"),
        ("`one` `two`", "0da`", "`two`"),
        ("prefix \"one\"", "0di\"", "prefix \"\""),
    ] {
        let (mut editor, mut value) = normal(text);
        type_keys(&mut editor, &mut value, keys);
        assert_eq!(value, expected, "{text:?} {keys}");
    }
}

#[test]
fn empty_inner_objects_allow_change_but_deletes_do_not_destroy_the_yank() {
    let (mut editor, mut text) = normal("word ()");
    type_keys(&mut editor, &mut text, "0yiw$di(p");
    assert_eq!(text, "word ()word");
    type_keys(&mut editor, &mut text, "u0wci(inside");
    editor.escape(&text);
    assert_eq!(text, "word (inside)");
    type_keys(&mut editor, &mut text, "u");
    assert_eq!(text, "word ()");
}

#[test]
fn visual_objects_select_whole_words_or_delimited_contents() {
    let (mut editor, mut text) = normal("one (two three) four");
    type_keys(&mut editor, &mut text, "0wlvib");
    let selected = editor.selection(&text).unwrap();
    assert_eq!(selected, 5..14);
    type_keys(&mut editor, &mut text, "cNEW");
    editor.escape(&text);
    assert_eq!(text, "one (NEW) four");
    type_keys(&mut editor, &mut text, "u0viwd");
    assert_eq!(text, " (two three) four");
}

#[test]
fn missing_objects_and_cancelled_prefixes_are_safe_noops() {
    for keys in ["di(", "ci\"", "da]", "yiZ", "d9i{", "vib"] {
        let (mut editor, mut text) = normal("keep this");
        type_keys(&mut editor, &mut text, keys);
        assert_eq!(text, "keep this", "{keys}");
        assert_ne!(editor.mode, EditMode::Insert, "{keys}");
    }
    for prefix in ["di", "ca", "y2i", "f", "df", "t"] {
        let (mut editor, mut text) = normal("keep this");
        type_keys(&mut editor, &mut text, prefix);
        assert!(editor.is_pending());
        assert!(!editor.escape(&text));
        assert!(!editor.is_pending());
        type_keys(&mut editor, &mut text, "l");
        assert_eq!(text, "keep this");
        assert!(editor.escape(&text));
    }
}

#[test]
fn character_searches_repeat_in_both_directions_and_take_literal_digit_targets() {
    let (mut editor, mut text) = normal("a1b1c1d");
    for (keys, position) in [
        ("0f1", 1),
        (";", 3),
        (";", 5),
        (",", 3),
        ("F1", 1),
        (",", 3),
        ("0t1", 0),
        (";", 2),
        (";", 4),
        (",", 2),
        ("0", 0),
        ("3f1", 5),
    ] {
        type_keys(&mut editor, &mut text, keys);
        assert_eq!(editor.cursor(&text), position, "{keys}");
    }
}

#[test]
fn operators_accept_find_till_repeat_and_pair_matching_motions() {
    for (text, keys, expected) in [
        ("abc,def,ghi", "0dt,", ",def,ghi"),
        ("abc,def,ghi", "0df,", "def,ghi"),
        ("abc,def,ghi", "0f,dt,", "abc,ghi"),
        ("abc,def,ghi", "0d2f,", "ghi"),
        ("abc,def,ghi", "$dF,", "abc,def"),
        ("abc,def,ghi", "$dT,", "abc,def,"),
        ("abc,def,ghi", "0f,d;", "abcghi"),
        ("one (two) three", "0d%", " three"),
        ("one (two) three", "04l%d%", "one  three"),
        ("界,👩‍💻,e\u{301}", "0d2f,", "e\u{301}"),
    ] {
        let (mut editor, mut value) = normal(text);
        type_keys(&mut editor, &mut value, keys);
        assert_eq!(value, expected, "{text:?} {keys}");
    }
}

#[test]
fn all_forms_accept_objects_and_find_keys_without_triggering_field_navigation() {
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    for form in [
        Form::event(date, Time(420), None),
        Form::task(date),
        Form::command(),
        Form::search(),
        Form::go_to_date(),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let mut app = App::new(store, Config::default(), date);
        app.mode = Mode::Form(form);
        for c in "one j two k".chars() {
            app.handle(key(c)).unwrap();
        }
        app.handle(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE))
            .unwrap();
        for c in "0fjdiw".chars() {
            app.handle(key(c)).unwrap();
        }
        assert!(
            matches!(&app.mode, Mode::Form(form) if form.active == 0 && form.fields[0].value == "one  two k")
        );
        for c in "0dfk".chars() {
            app.handle(key(c)).unwrap();
        }
        assert!(
            matches!(&app.mode, Mode::Form(form) if form.active == 0 && form.fields[0].value.is_empty())
        );
        assert!(app.store.events.is_empty());
    }
}
