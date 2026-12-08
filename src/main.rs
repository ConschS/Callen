use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::Command,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use callen::{
    app::{App, Effect, Mode},
    config::{Config, default_data_dir},
    demo,
    storage::Store,
    text_input::EditMode,
    ui,
};
use clap::Parser;
use crossterm::{
    cursor::SetCursorStyle,
    event::{self, Event, KeyEventKind},
    execute,
};

#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Inside Callen: ? help · a add/repeat · m move · Space stretch · Tab tasks · :w save · ZZ save and exit · ZQ discard and exit\nTry --demo for a disposable sample calendar."
)]
struct Args {
    /// Directory containing events/, tasks/, and optional config.yaml
    #[arg(long, conflicts_with = "demo")]
    data_dir: Option<PathBuf>,
    /// Use sample files in a temporary directory; discard them on exit
    #[arg(long)]
    demo: bool,
    /// Validate all files and print counts without opening the terminal UI
    #[arg(long)]
    check: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let temporary = if args.demo {
        Some(tempfile::tempdir()?)
    } else {
        None
    };
    let root = match (&temporary, args.data_dir) {
        (Some(dir), _) => dir.path().to_path_buf(),
        (_, Some(path)) => path,
        _ => default_data_dir()?,
    };
    let config = Config::load(&root.join("config.yaml"))?;
    let mut store = Store::open(root)?;
    let today = chrono::Local::now().date_naive();
    if args.demo {
        demo::seed(&mut store, today)?;
    }
    if args.check {
        println!(
            "{} events, {} tasks · {}",
            store.events.len(),
            store.tasks.len(),
            store.root.display()
        );
        return Ok(());
    }
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "Run Callen in an interactive terminal, or use --check"
    );
    let mut app = App::new(store, config, today);
    app.clipboard = Box::<callen::clipboard::SystemClipboard>::default();
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result
}

/// Restore the user's default shape on ordinary exit, errors, and unwinding.
struct RestoreCursorShape;

impl Drop for RestoreCursorShape {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), SetCursorStyle::DefaultUserShape);
    }
}

fn cursor_style(app: &App) -> SetCursorStyle {
    if app.message.is_none()
        && let Mode::Form(form) = &app.mode
    {
        match form.editor.mode {
            EditMode::Insert => SetCursorStyle::SteadyBar,
            EditMode::Normal | EditMode::Visual => SetCursorStyle::SteadyBlock,
            EditMode::Replace => SetCursorStyle::SteadyUnderScore,
        }
    } else {
        SetCursorStyle::DefaultUserShape
    }
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    let _restore_cursor_shape = RestoreCursorShape;
    let mut previous_cursor_style = None;
    loop {
        app.fit_width(terminal.size()?.width);
        let style = cursor_style(app);
        if previous_cursor_style != Some(style) {
            execute!(terminal.backend_mut(), style)?;
            previous_cursor_style = Some(style);
        }
        terminal.draw(|frame| ui::draw(frame, app))?;
        // Refresh clock-dependent indicators while idle, without moving the
        // cursor or busy-waiting. Input and resize events still respond at once.
        if event::poll(Duration::from_secs(1))?
            && let Event::Key(key) = event::read()?
        {
            if key.kind == KeyEventKind::Release {
                continue;
            }
            match app.handle(key) {
                Ok(Effect::Quit) => return Ok(()),
                Ok(Effect::None) => (),
                Ok(Effect::Edit(path)) => {
                    execute!(terminal.backend_mut(), SetCursorStyle::DefaultUserShape)?;
                    // The external editor may change the terminal's shape.
                    previous_cursor_style = None;
                    let result = edit_file(terminal, app, path);
                    if let Err(error) = result {
                        app.message = Some(format!("{error:#}"));
                    }
                }
                Err(error) => app.message = Some(format!("{error:#}")),
            }
        }
    }
}

fn edit_file(terminal: &mut ratatui::DefaultTerminal, app: &mut App, path: PathBuf) -> Result<()> {
    let command = app.config.editor_command();
    let parts = shlex::split(&command).context("Editor command has invalid quoting")?;
    ensure!(
        !parts.is_empty(),
        "Set an editor in config.yaml, VISUAL, or EDITOR"
    );
    // Edit a copy of the current buffer, including unsaved changes. The real
    // record stays untouched until :w or ZZ, even if the editor saves its copy.
    let before = app.store.raw(&path)?;
    let editor_text = app.store.editor_text(&path)?;
    let mut copy = tempfile::Builder::new()
        .prefix(".callen-edit-")
        .suffix(".md")
        .tempfile_in(path.parent().context("Record has no parent directory")?)?;
    copy.write_all(editor_text.as_bytes())?;
    ratatui::restore();
    let status = Command::new(&parts[0])
        .args(&parts[1..])
        .arg(copy.path())
        .status();
    *terminal = ratatui::init();
    let after = match std::fs::read_to_string(copy.path()) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    // Remove the temporary .md before loading the record directories.
    copy.close()?;
    let reload = app.store.editor_finished(&path, before, after);
    app.normalize();
    reload?;
    let status = status.with_context(|| format!("Could not start editor {command:?}"))?;
    ensure!(status.success(), "Editor exited with {status}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use callen::form::Form;

    #[test]
    fn terminal_cursor_shape_follows_editing_mode_even_with_empty_text() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        let date = chrono::NaiveDate::from_ymd_opt(2026, 9, 21).unwrap();
        let mut app = App::new(store, Config::default(), date);
        assert_eq!(cursor_style(&app), SetCursorStyle::DefaultUserShape);
        app.mode = Mode::Form(Form::search());
        for (mode, expected) in [
            (EditMode::Insert, SetCursorStyle::SteadyBar),
            (EditMode::Normal, SetCursorStyle::SteadyBlock),
            (EditMode::Visual, SetCursorStyle::SteadyBlock),
            (EditMode::Replace, SetCursorStyle::SteadyUnderScore),
        ] {
            let Mode::Form(form) = &mut app.mode else {
                unreachable!()
            };
            assert!(form.fields[0].value.is_empty());
            form.editor.mode = mode;
            assert_eq!(cursor_style(&app), expected);
        }
    }
}
