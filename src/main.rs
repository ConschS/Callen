use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::Command,
};

use anyhow::{Context, Result, ensure};
use callen::{
    app::{App, Effect},
    config::{Config, default_data_dir},
    demo,
    storage::Store,
    ui,
};
use clap::Parser;
use crossterm::event::{self, Event, KeyEventKind};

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
    let today = chrono::Utc::now()
        .with_timezone(&config.timezone.parse::<chrono_tz::Tz>()?)
        .date_naive();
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
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    loop {
        app.fit_width(terminal.size()?.width);
        terminal.draw(|frame| ui::draw(frame, app))?;
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Release {
                continue;
            }
            match app.handle(key) {
                Ok(Effect::Quit) => return Ok(()),
                Ok(Effect::None) => (),
                Ok(Effect::Edit(path)) => {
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
