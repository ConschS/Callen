use callen::{
    app::{App, Mode},
    config::Config,
    form::Form,
    model::Time,
    storage::Store,
    ui,
};
use chrono::NaiveDate;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, style::Modifier};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn empty_normal_fields_have_a_visible_native_cursor_in_every_prompt() {
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    for (width, height) in [(44, 20), (100, 28)] {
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
            app.fit_width(width);
            app.mode = Mode::Form(form);
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            assert!(terminal.backend().cursor_visible());
            let start = terminal.backend().cursor_position();
            app.handle(key(KeyCode::Esc)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            assert!(terminal.backend().cursor_visible());
            assert_eq!(terminal.backend().cursor_position(), start);
            assert_eq!(
                terminal.backend().buffer()[(start.x, start.y)].symbol(),
                " "
            );
            // Hardware shape, not reversed glyphs, distinguishes Normal mode.
            assert!(
                !terminal.backend().buffer()[(start.x, start.y)]
                    .modifier
                    .contains(Modifier::REVERSED)
            );
            app.handle(key(KeyCode::Char('i'))).unwrap();
            for c in "abc".chars() {
                app.handle(key(KeyCode::Char(c))).unwrap();
            }
            app.handle(key(KeyCode::Esc)).unwrap();
            app.handle(key(KeyCode::Char('d'))).unwrap();
            app.handle(key(KeyCode::Char('d'))).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            assert!(terminal.backend().cursor_visible());
            assert_eq!(terminal.backend().cursor_position(), start);
            app.handle(key(KeyCode::Esc)).unwrap();
            terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
            assert!(!terminal.backend().cursor_visible());
        }
    }
}

#[test]
fn nonempty_normal_cursor_is_not_double_inverted_and_visual_selection_still_shows() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_owned()).unwrap();
    let date = NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
    let mut app = App::new(store, Config::default(), date);
    app.fit_width(100);
    app.mode = Mode::Form(Form::search());
    for c in "word".chars() {
        app.handle(key(KeyCode::Char(c))).unwrap();
    }
    app.handle(key(KeyCode::Esc)).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let at = terminal.backend().cursor_position();
    assert_eq!(terminal.backend().buffer()[(at.x, at.y)].symbol(), "d");
    assert!(
        !terminal.backend().buffer()[(at.x, at.y)]
            .modifier
            .contains(Modifier::REVERSED)
    );
    for c in "viw".chars() {
        app.handle(key(KeyCode::Char(c))).unwrap();
    }
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let at = terminal.backend().cursor_position();
    assert!(
        terminal.backend().buffer()[(at.x, at.y)]
            .modifier
            .contains(Modifier::REVERSED)
    );
}
