//! Developer preview/benchmark using the actual renderer, without touching user data.
//! cargo run --release --example visual_check -- --bench
//! cargo run --release --example visual_check > target/callen-preview.svg

use std::{cell::Cell, fmt::Write as _, io, io::Write as _, rc::Rc, time::Instant};

use anyhow::Result;
use callen::{
    app::App,
    config::Config,
    model::{Event, Time},
    storage::{Document, Store},
    ui,
};
use chrono::{Days, NaiveDate};
use ratatui::{
    Terminal, TerminalOptions, Viewport,
    backend::{CrosstermBackend, TestBackend},
    layout::Rect,
    style::{Color, Modifier},
};

const WIDTH: u16 = 136;
const HEIGHT: u16 = 38;

fn sample() -> Result<(tempfile::TempDir, App)> {
    let dir = tempfile::tempdir()?;
    let store = Store::open(dir.path().to_owned())?;
    let sunday = NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
    let mut app = App::new(store, Config::default(), sunday + Days::new(5));
    for (day, start, end, title, color) in [
        (0, 600, 720, "church", 1),
        (1, 570, 660, "COMM 105", 0),
        (1, 660, 750, "COMM 196", 0),
        (1, 750, 810, "eat lunch", 2),
        (1, 810, 855, "relax", 2),
        (1, 945, 975, "walk", 2),
        (1, 975, 1050, "practice", 2),
        (1, 1080, 1215, "CS project", 2),
        (1, 1230, 1275, "CS prep", 1),
        (2, 570, 660, "CPSC 110", 0),
        (2, 675, 720, "lunch", 1),
        (2, 720, 900, "110 lab", 0),
        (2, 900, 960, "prep", 2),
        (2, 960, 1020, "105 A3", 2),
        (2, 1020, 1110, "eat & rest", 2),
        (2, 1110, 1200, "meetup", 1),
        (2, 1200, 1260, "dinner", 2),
        (3, 570, 660, "COMM 105", 0),
        (3, 660, 750, "COMM 196", 0),
        (3, 780, 810, "ECON", 1),
        (3, 840, 900, "105 disc", 0),
        (3, 960, 1050, "CS prep", 1),
        (3, 1215, 1275, "econ vids", 1),
        (4, 570, 660, "CPSC 110", 0),
        (4, 660, 750, "MATH 100", 0),
        (4, 750, 840, "ECON 101", 0),
        (5, 600, 720, "MATH 100", 0),
        (5, 840, 900, "101 disc", 0),
        (5, 1020, 1110, "CS Pset", 1),
        // Off-grid, tiny and overlapping events exercise the same fill path.
        (6, 542, 545, "!", 2),
        (6, 660, 750, "Reading", 1),
        (6, 705, 735, "Call", 2),
    ] {
        app.store.create_event(Document {
            facts: Event {
                title: title.into(),
                date: sunday + Days::new(day),
                start: Time(start),
                end: Time(end),
                color,
                task: None,
                rrule: None,
                repeat_end: None,
                skips: vec![],
                overrides: Default::default(),
                extra: Default::default(),
            },
            body: String::new(),
        })?;
    }
    app.store.save()?; // Only the disposable fixture, never the user's calendar.
    app.time = Time(450);
    app.fit_width(WIDTH);
    Ok((dir, app))
}

#[derive(Clone)]
struct CountBytes(Rc<Cell<usize>>);
impl io::Write for CountBytes {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.set(self.0.get() + bytes.len());
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn benchmark(app: &mut App) -> Result<()> {
    let mut samples = Vec::new();
    let mut output_bytes = 0;
    let now = app.date.and_hms_opt(15, 0, 0).unwrap();
    for _ in 0..9 {
        let counter = Rc::new(Cell::new(0));
        let backend = CrosstermBackend::new(CountBytes(counter.clone()));
        let mut terminal = Terminal::with_options(
            backend,
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, WIDTH, HEIGHT)),
            },
        )?;
        terminal.draw(|frame| ui::draw_at(frame, app, now))?;
        let before = counter.get();
        let start = Instant::now();
        for index in 0..1000 {
            // Cursor movement exercises actual incremental terminal diffs.
            app.time = Time(420 + (index % 60) * 15);
            terminal.draw(|frame| ui::draw_at(frame, app, now))?;
        }
        samples.push(start.elapsed().as_secs_f64() * 1_000_000.0 / 1000.0);
        output_bytes = counter.get() - before;
        let idle = counter.get();
        terminal.draw(|frame| ui::draw_at(frame, app, now))?;
        println!("idle redraw: {} bytes", counter.get() - idle);
    }
    samples.sort_by(f64::total_cmp);
    println!(
        "median: {:.2} us/frame; 1000 cursor frames: {output_bytes} bytes",
        samples[4]
    );
    Ok(())
}

fn rgb(color: Color, background: bool) -> String {
    let (r, g, b) = match color {
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Indexed(index @ 16..=231) => {
            let index = index - 16;
            let channel = |value| if value == 0 { 0 } else { 55 + value * 40 };
            (
                channel(index / 36),
                channel(index / 6 % 6),
                channel(index % 6),
            )
        }
        Color::Indexed(index @ 232..=255) => {
            let c = 8 + (index - 232) * 10;
            (c, c, c)
        }
        Color::Reset => {
            if background {
                (12, 12, 12)
            } else {
                (230, 230, 230)
            }
        }
        _ => (190, 190, 190),
    };
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn preview(app: &App) -> Result<()> {
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT))?;
    let now = app.date.and_hms_opt(15, 0, 0).unwrap();
    terminal.draw(|frame| ui::draw_at(frame, app, now))?;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\"><rect width=\"100%\" height=\"100%\" fill=\"#0c0c0c\"/>",
        WIDTH * 12,
        HEIGHT * 24,
        WIDTH * 12,
        HEIGHT * 24
    );
    let buffer = terminal.backend().buffer();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let cell = &buffer[(x, y)];
            if cell.bg != Color::Reset {
                write!(
                    svg,
                    "<rect x=\"{}\" y=\"{}\" width=\"12\" height=\"24\" fill=\"{}\"/>",
                    x * 12,
                    y * 24,
                    rgb(cell.bg, true)
                )?;
            }
            // Terminal block/line glyphs fill their cells; font SVG metrics
            // would otherwise introduce gaps that are absent in the real UI.
            if cell.symbol() == "▏" {
                write!(
                    svg,
                    "<path d=\"M{} {}v24\" stroke=\"{}\" stroke-width=\"1\"/>",
                    x * 12,
                    y * 24,
                    rgb(cell.fg, false)
                )?;
            } else if matches!(cell.symbol(), "▌" | "▐") {
                let offset = if cell.symbol() == "▐" { 6 } else { 0 };
                write!(
                    svg,
                    "<rect x=\"{}\" y=\"{}\" width=\"6\" height=\"24\" fill=\"{}\"/>",
                    x * 12 + offset,
                    y * 24,
                    rgb(cell.fg, false)
                )?;
            } else if cell.symbol() != " " && !cell.symbol().is_empty() {
                let symbol = cell
                    .symbol()
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                write!(
                    svg,
                    "<text x=\"{}\" y=\"{}\" fill=\"{}\" font-family=\"Noto Sans Mono, monospace\" font-size=\"19\" font-weight=\"{}\">{symbol}</text>",
                    x * 12,
                    y * 24 + 19,
                    rgb(cell.fg, false),
                    if cell.modifier.contains(Modifier::BOLD) {
                        700
                    } else {
                        400
                    }
                )?;
            }
            if cell.modifier.contains(Modifier::UNDERLINED) {
                write!(
                    svg,
                    "<path d=\"M{} {}h12\" stroke=\"{}\" stroke-width=\"1\"/>",
                    x * 12,
                    y * 24 + 23,
                    rgb(cell.underline_color, false)
                )?;
            }
        }
    }
    svg.push_str("</svg>");
    io::stdout().write_all(svg.as_bytes())?;
    Ok(())
}

fn main() -> Result<()> {
    let (_dir, mut app) = sample()?;
    if std::env::args().any(|arg| arg == "--bench") {
        benchmark(&mut app)
    } else {
        preview(&app)
    }
}
