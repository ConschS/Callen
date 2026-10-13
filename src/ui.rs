//! Ratatui views. Calendar days keep one event lane regardless of overlaps.

use chrono::{Days, Local};
use ratatui::{
    Frame,
    layout::{Alignment, Margin, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

use crate::{
    app::{App, Boundary, Mode, Screen},
    form::{Form, Kind},
    model::{Time, format_duration},
};

const COLORS: [Color; 8] = [
    Color::Rgb(204, 36, 29),
    Color::Rgb(214, 153, 33),
    Color::Rgb(152, 151, 26),
    Color::Rgb(69, 133, 136),
    Color::Rgb(177, 98, 134),
    Color::Rgb(104, 157, 106),
    Color::Rgb(214, 93, 14),
    Color::Rgb(168, 153, 132),
];

const CURSOR_COLOR: Color = Color::Indexed(237);
const HOUR_LINE_COLOR: Color = Color::Indexed(244);
const QUARTER_LINE_COLOR: Color = Color::Indexed(238);
const DAY_LINE_COLOR: Color = Color::Indexed(243);

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if area.width < 44 || area.height < 20 {
        frame.render_widget(
            Paragraph::new(
                "Callen needs at least 44 columns × 20 rows.\nResize the terminal; Ctrl-C exits.",
            )
            .wrap(Wrap { trim: false }),
            area,
        );
        return;
    }
    let content = area.inner(Margin::new(1, 1));
    match app.screen {
        Screen::Calendar => calendar(frame, app, content),
        Screen::Tasks => tasks(frame, app, content),
    }
    match &app.mode {
        Mode::Browse => {
            let mut details = Vec::new();
            if app.screen == Screen::Calendar
                && let Some(hovered) = app.hovered_occurrence()
            {
                let event = &hovered.occurrence;
                if !event.start.0.is_multiple_of(app.config.slot_minutes)
                    || !event.end.0.is_multiple_of(app.config.slot_minutes)
                {
                    details.push(format!("{}–{}", event.start, event.end));
                }
            }
            if let Some(task) = app
                .store
                .tasks
                .iter()
                .find(|t| Some(&t.link()) == app.carried_task.as_ref())
            {
                details.push(format!(
                    "Carrying: {} · a place · Esc cancel",
                    task.facts().title
                ));
            }
            if let Some(query) = app.search_query() {
                details.push(format!("/{query} · n/N next/previous · Esc clear"));
            }
            if !details.is_empty() {
                if details.len() == 1 && app.carried_task.is_none() && app.search_query().is_none()
                {
                    details.push("q snap to grid · u undo".into());
                }
                footer(frame, area, details.join(" · "));
            }
            if let Some(prefix) = app.quit_prefix() {
                footer(
                    frame,
                    area,
                    if prefix == 'Z' {
                        "Z · Z save/quit · Q discard/quit · Esc cancel".into()
                    } else {
                        "Q · Q discard and exit · Esc cancel".into()
                    },
                );
            }
            if app.task_jump_pending() {
                footer(frame, area, "g · g first task · Esc cancel".into());
            }
        }
        Mode::Help { scroll } => help(frame, area, *scroll),
        Mode::Form(form) => form_view(frame, form, area),
        Mode::Place { start, end } => footer(
            frame,
            area,
            format!("{start}–{end} · h/l size · a/Enter details · Esc cancel"),
        ),
        Mode::Stretch { path, boundary, .. } => {
            let edge = match boundary {
                Boundary::Start => "start",
                Boundary::End => "end",
            };
            let series = if app
                .store
                .events
                .iter()
                .any(|event| &event.path == path && event.facts().rrule.is_some())
            {
                "occurrence "
            } else {
                ""
            };
            footer(
                frame,
                area,
                format!(
                    "Stretch {series}{edge}  ·  h/l adjust  ·  u undo  ·  Space/Enter/Esc keep"
                ),
            );
        }
        Mode::Move {
            path,
            start,
            source_date,
            ..
        } => {
            let series = app.store.events.iter().find(|event| &event.path == path);
            let duration = series.map_or(0, |event| {
                event.facts().span(*source_date).duration() as u16
            });
            let kind = if series.is_some_and(|event| event.facts().rrule.is_some()) {
                "occurrence "
            } else {
                ""
            };
            footer(
                frame,
                area,
                format!(
                    "Move {kind}{} {start}–{} · h/j/k/l move · m/Enter apply · Esc cancel",
                    app.date,
                    Time(start.0 + duration)
                ),
            );
        }
    }
    if let Some(message) = &app.message {
        let popup = centered(area, 74, 14);
        let inner = panel(frame, popup, "Notice");
        frame.render_widget(
            Paragraph::new(format!("{message}\n\nEnter / Esc dismiss")).wrap(Wrap { trim: false }),
            inner,
        );
    }
}

/// Grid-aligned fills occupy complete cells; off-grid events use partial edges.
/// Day rules use independently colored underlines, keeping both axes continuous.
struct CalendarGrid {
    x: u16,
    y: u16,
    column_step: u16,
    height: u16,
    columns: u16,
    days: u16,
}

impl CalendarGrid {
    fn new(area: Rect, columns: u16) -> Self {
        Self {
            x: area.x + 10,
            y: area.y + 3,
            column_step: 2,
            height: area.height - 4,
            columns,
            days: 7,
        }
    }

    fn row_y(&self, day: u16) -> u16 {
        self.y + (u32::from(day) * u32::from(self.height) / u32::from(self.days)) as u16
    }

    fn cell(&self, day: u16, column: u16) -> Rect {
        Rect::new(
            self.x + column * self.column_step,
            self.row_y(day) + 1,
            self.column_step,
            self.row_y(day + 1) - self.row_y(day),
        )
    }

    fn fill_area(&self, day: u16, first: u16, last: u16) -> Rect {
        Rect::new(
            self.x + first * self.column_step,
            self.row_y(day) + 1,
            (last - first + 1) * self.column_step,
            self.row_y(day + 1) - self.row_y(day),
        )
    }

    fn paint_fill(&self, frame: &mut Frame, rect: Rect, color: Color, clear: bool) {
        if clear {
            frame.render_widget(Clear, rect);
        }
        for y in rect.y..rect.bottom() {
            for x in rect.x..rect.right() {
                frame.buffer_mut()[(x, y)].set_bg(color);
            }
        }
    }

    fn paint_event(
        &self,
        frame: &mut Frame,
        day: u16,
        minutes: std::ops::Range<u16>,
        view: std::ops::Range<u16>,
        step: u16,
        color: Color,
    ) -> Rect {
        // Map minutes to half-character positions, rather than expanding to
        // whole grid slots. Standard half blocks work with default/transparent
        // backgrounds and need no reversed colors. Keep tiny events visible.
        let units = self.column_step * 2;
        let position = |minute: u16| {
            (((u32::from(minute - view.start) * u32::from(units)) + u32::from(step / 2))
                / u32::from(step)) as u16
        };
        let mut left = position(minutes.start.max(view.start));
        let mut right = position(minutes.end.min(view.end));
        if right <= left {
            right = (left + 1).min(self.columns * units);
            left = right - 1;
        }
        let top = self.row_y(day) + 1;
        let height = self.row_y(day + 1) - self.row_y(day);
        for column in left / 2..right.div_ceil(2) {
            let partial_left = column * 2 < left;
            let partial_right = column * 2 + 2 > right;
            for y in top..top + height {
                let cell = &mut frame.buffer_mut()[(self.x + column, y)];
                let background = cell.bg;
                cell.reset();
                if partial_left || partial_right {
                    cell.set_symbol(if partial_left { "▐" } else { "▌" })
                        .set_fg(color)
                        .set_bg(background);
                } else {
                    cell.set_bg(color);
                }
            }
        }
        // Only restore boundaries that actually fall on grid lines.
        for (minute, position) in [
            (minutes.start.max(view.start), left),
            (minutes.end.min(view.end), right),
        ] {
            if (minute - view.start).is_multiple_of(step) && (position != left || right >= left + 2)
            {
                self.draw_edge(
                    frame,
                    Rect::new(self.x + position / 2, top, 1, height),
                    position / units,
                    view.start,
                    step,
                );
            }
        }
        // Titles use only fully filled characters, leaving fractional ends intact.
        let text_start = left.div_ceil(2) + u16::from(left.is_multiple_of(units));
        Rect::new(
            self.x + text_start,
            top,
            (right / 2).saturating_sub(text_start),
            height,
        )
    }

    fn vertical_style(&self, column: u16, start: u16, step: u16) -> Style {
        let minute = start + column * step;
        let color = if column == 0 || column == self.columns || minute.is_multiple_of(60) {
            HOUR_LINE_COLOR
        } else {
            QUARTER_LINE_COLOR
        };
        Style::default().fg(color)
    }

    fn draw_edge(&self, frame: &mut Frame, rect: Rect, column: u16, start: u16, step: u16) {
        for y in rect.y..rect.bottom() {
            frame.buffer_mut()[(rect.x, y)]
                .set_symbol("▏")
                .set_style(self.vertical_style(column, start, step));
        }
    }

    fn frame_fill(
        &self,
        frame: &mut Frame,
        rect: Rect,
        first: u16,
        last: u16,
        start: u16,
        step: u16,
    ) {
        // Draw only the event's outer boundaries over the existing backgrounds.
        // Never clear neighboring fills to manufacture a gap.
        for (x, column) in [(rect.x, first), (rect.right(), last + 1)] {
            self.draw_edge(
                frame,
                Rect::new(x, rect.y, 1, rect.height),
                column,
                start,
                step,
            );
        }
    }

    fn draw(&self, frame: &mut Frame, start: u16, step: u16) {
        for column in 0..=self.columns {
            let rect = Rect::new(
                self.x + column * self.column_step,
                self.y + 1,
                1,
                self.height,
            );
            self.draw_edge(frame, rect, column, start, step);
        }
    }

    fn draw_day_lines(&self, frame: &mut Frame) {
        // Underline color is independent of the glyph foreground. It avoids
        // recoloring either arm of a crossing and leaves only the terminal's
        // small underline offset between the fill and the next day's contents.
        let style = Style::default()
            .underlined()
            .underline_color(DAY_LINE_COLOR);
        let right = self.x + self.columns * self.column_step;
        for day in 0..=self.days {
            for x in self.x..right {
                frame.buffer_mut()[(x, self.row_y(day))].set_style(style);
            }
        }
    }
}

fn calendar(frame: &mut Frame, app: &App, area: Rect) {
    let first_date = app.first_date;
    let last_date = first_date + Days::new(6);
    line(
        frame,
        Rect::new(area.x, area.y, area.width, 1),
        format!(
            "{} — {}",
            first_date.format("%b %d"),
            last_date.format("%b %d, %Y")
        ),
        Style::default(),
    );
    let grid = CalendarGrid::new(area, app.visible_slots);
    let start = app.view_start;
    let step = app.config.slot_minutes;
    grid.draw(frame, start, step);
    let end = start + app.visible_slots * step;
    let mut label_end = 0;
    for column in 0..app.visible_slots {
        let minute = start + column * step;
        let x = grid.cell(0, column).x;
        let label = Time(minute).to_string();
        let width = label.len() as u16;
        if (column == 0 || minute.is_multiple_of(60)) && x >= label_end && x + width <= area.right()
        {
            line(
                frame,
                Rect::new(x, area.y + 2, width, 1),
                label,
                Style::default(),
            );
            label_end = x + width + 1;
        }
    }
    let end_label = Time(end).to_string();
    let width = end_label.len() as u16;
    let x = grid.x + grid.columns * grid.column_step + 1 - width;
    if x >= label_end {
        line(
            frame,
            Rect::new(x, area.y + 2, width, 1),
            end_label,
            Style::default(),
        );
    }
    let hovered = app.hovered_occurrence();
    let occurrences = match app.occurrences(first_date, last_date) {
        Ok(occurrences) => occurrences,
        Err(error) => {
            frame.render_widget(Paragraph::new(format!("{error:#}")), area);
            return;
        }
    };
    let moving = app.move_preview(first_date, last_date).ok().flatten();
    for day in 0..grid.days {
        let date = first_date + Days::new(u64::from(day));
        let first_cell = grid.cell(day, 0);
        let y = first_cell.y + (first_cell.height - 1) / 2;
        line(
            frame,
            Rect::new(area.x, y, 9, 1),
            date.format("%a %d").to_string(),
            Style::default(),
        );
        let mut indices: Vec<_> = occurrences
            .iter()
            .filter(|e| {
                e.occurrence.date == date
                    && e.occurrence.start.0 < end
                    && e.occurrence.end.0 > start
                    && !moving.as_ref().is_some_and(|preview| {
                        preview.event_index == e.event_index
                            && preview.source_date == e.occurrence.source_date
                    })
            })
            .collect();
        // Hovered events paint last so cycling exposes every overlapping title.
        indices.sort_by_key(|occurrence| Some(*occurrence) == hovered.as_ref());
        for occurrence in indices {
            let event = app.store.events[occurrence.event_index].facts();
            let style = Style::default().bg(COLORS[usize::from(event.color) % COLORS.len()]);
            let title_area = grid.paint_event(
                frame,
                day,
                occurrence.occurrence.start.0..occurrence.occurrence.end.0,
                start..end,
                step,
                COLORS[usize::from(event.color) % COLORS.len()],
            );
            event_title(frame, &event.title, title_area, style);
        }
        if let Some(preview) = &moving {
            for target in preview.occurrences.iter().filter(|target| {
                target.date == date && target.start.0 < end && target.end.0 > start
            }) {
                let title_area = grid.paint_event(
                    frame,
                    day,
                    target.start.0..target.end.0,
                    start..end,
                    step,
                    CURSOR_COLOR,
                );
                event_title(
                    frame,
                    &app.store.events[preview.event_index].facts().title,
                    title_area,
                    Style::default().bg(CURSOR_COLOR),
                );
            }
        }
        if date == app.date {
            if let Mode::Place {
                start: draft_start,
                end: draft_end,
            } = app.mode
            {
                let first = (draft_start.0.max(start) - start) / step;
                let last = (draft_end.0.min(end) - start).div_ceil(step) - 1;
                let preview = grid.fill_area(day, first, last);
                grid.paint_fill(frame, preview, CURSOR_COLOR, true);
                grid.frame_fill(frame, preview, first, last, start, step);
                let style = Style::default().bg(CURSOR_COLOR);
                frame.render_widget(
                    Paragraph::new("New event").style(style),
                    Rect::new(preview.x + 1, y, preview.width - 1, 1),
                );
            }
            let column = (app.time.0 - start) / step;
            let cell = grid.fill_area(day, column, column);
            grid.paint_fill(frame, cell, CURSOR_COLOR, false);
        }
    }
    grid.draw_day_lines(frame);
}

fn event_title(frame: &mut Frame, title: &str, area: Rect, style: Style) {
    let lines = wrap_event_title(title, area.width, area.height);
    let height = lines.len() as u16;
    if height == 0 {
        return;
    }
    let text_area = Rect::new(
        area.x,
        area.y + (area.height - height) / 2,
        area.width,
        height,
    );
    frame.render_widget(
        Paragraph::new(lines.into_iter().map(Line::from).collect::<Vec<_>>()).style(style),
        text_area,
    );
}

/// Wrap at word boundaries, splitting long words only when necessary. Measure
/// terminal columns and keep grapheme clusters intact (accents, CJK, and emoji).
fn wrap_event_title(title: &str, width: u16, height: u16) -> Vec<String> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let width = usize::from(width);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    for word in title.split_whitespace() {
        let word_width = Line::from(word).width();
        if !line.is_empty() {
            if used + 1 + word_width <= width {
                line.push(' ');
                line.push_str(word);
                used += 1 + word_width;
                continue;
            }
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        let span = Span::raw(word);
        for grapheme in span.styled_graphemes(Style::default()) {
            let columns = Line::from(grapheme.symbol).width();
            // A two-column glyph cannot fit a one-column box. Indicate the
            // omitted glyph rather than spilling out or silently dropping it.
            let (symbol, columns) = if columns > width {
                ("…", 1)
            } else {
                (grapheme.symbol, columns)
            };
            if used + columns > width {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            line.push_str(symbol);
            used += columns;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > usize::from(height) {
        lines.truncate(usize::from(height));
        let last = lines.last_mut().unwrap();
        let span = Span::raw(last.as_str());
        let mut columns = 0;
        let mut bytes = 0;
        for grapheme in span.styled_graphemes(Style::default()) {
            columns += Line::from(grapheme.symbol).width();
            if columns > width - 1 {
                break;
            }
            bytes += grapheme.symbol.len();
        }
        last.truncate(bytes);
        last.truncate(last.trim_end().len());
        last.push('…');
    }
    lines
}

fn tasks(frame: &mut Frame, app: &App, area: Rect) {
    let rows = app.task_rows();
    let forest = app.store.task_forest();
    let summaries = forest.summaries(&app.store);
    line(
        frame,
        Rect::new(area.x, area.y, area.width, 1),
        "Tasks",
        Style::default(),
    );
    let slots = 7usize;
    let first = app.task_index.saturating_sub(slots - 1);
    let last = (first + slots).min(rows.len());
    let count = if rows.is_empty() {
        "0 tasks".to_owned()
    } else {
        format!("{}–{} of {}", first + 1, last, rows.len())
    };
    frame.render_widget(
        Paragraph::new(count)
            .alignment(Alignment::Right)
            .style(Style::default().dim()),
        Rect::new(area.x + 6, area.y, area.width - 6, 1),
    );

    let width = area.width - 1;
    let title_width = width / 2;
    let rest = width - title_width;
    let time_width = rest * 3 / 10;
    let unblocked_width = rest * 3 / 10;
    let edges = [
        area.x,
        area.x + title_width,
        area.x + title_width + time_width,
        area.x + title_width + time_width + unblocked_width,
        area.x + width,
    ];
    let top = area.y + 3;
    let height = area.height - 4;
    let row_y = |row: usize| top + (row as u32 * u32::from(height) / slots as u32) as u16;
    let cell = |column: usize, y: u16| {
        Rect::new(
            edges[column] + 1,
            y,
            edges[column + 1] - edges[column] - 1,
            1,
        )
    };
    for (column, label) in ["Task", "Time", "Unblocked", "Deadline"].iter().enumerate() {
        let rect = cell(column, top - 1);
        let label = if column == 2 && rect.width < 9 {
            "Left"
        } else if column == 3 && rect.width < 8 {
            "Due"
        } else {
            label
        };
        frame.render_widget(
            Paragraph::new(label).alignment(if column == 0 {
                Alignment::Left
            } else {
                Alignment::Right
            }),
            rect,
        );
    }
    for row in 0..slots {
        let index = first + row;
        let Some(task_row) = rows.get(index) else {
            continue;
        };
        let task = &app.store.tasks[task_row.index];
        let summary = summaries[task_row.index];
        let start = row_y(row) + 1;
        let end = row_y(row + 1);
        // The bottom rule is an underline on the row's last cell.
        let row_height = end - start + 1;
        if index == app.task_index {
            frame.render_widget(
                Block::default().style(Style::default().bg(CURSOR_COLOR)),
                Rect::new(area.x, start, width, row_height),
            );
        }
        let y = start + (row_height - 1) / 2;
        let facts = task.facts();
        let deadline = forest.deadlines[task_row.index];
        let due = deadline.map_or_else(
            || "?".into(),
            |deadline| {
                if cell(3, y).width >= 10 {
                    deadline.to_string()
                } else {
                    deadline.format("%m-%d").to_string()
                }
            },
        );
        let marker = if facts.kind == crate::model::TaskKind::Group {
            if app.task_collapsed(task_row.index) {
                "▸ "
            } else {
                "▾ "
            }
        } else if facts.completed {
            "✓ "
        } else {
            ""
        };
        let indent = "  ".repeat(task_row.depth.min(usize::from(cell(0, y).width / 4)));
        let orphan = if forest.orphans[task_row.index] {
            "! "
        } else {
            ""
        };
        let values = [
            format!("{indent}{orphan}{marker}{}", facts.title),
            format_duration(summary.minutes),
            format_duration(summary.unblocked),
            due,
        ];
        for (column, mut value) in values.into_iter().enumerate() {
            let rect = cell(column, y);
            if matches!(column, 1 | 2) && value.len() > usize::from(rect.width) {
                value.retain(|character| character != ' ');
                if value.len() > usize::from(rect.width) {
                    let minutes = if column == 1 {
                        summary.minutes
                    } else {
                        summary.unblocked
                    };
                    value = format!("{minutes}m");
                }
            }
            let style = if summary.completed {
                Style::default().dim()
            } else if column == 3 && deadline.is_some_and(|date| date < Local::now().date_naive()) {
                Style::default().fg(COLORS[0])
            } else {
                Style::default()
            };
            frame.render_widget(
                Paragraph::new(value)
                    .style(style)
                    .alignment(if column == 0 {
                        Alignment::Left
                    } else {
                        Alignment::Right
                    }),
                rect,
            );
        }
    }
    for (column, x) in edges.into_iter().enumerate() {
        let color = if column == 0 || column == 4 {
            HOUR_LINE_COLOR
        } else {
            QUARTER_LINE_COLOR
        };
        for y in top + 1..=row_y(slots) {
            frame.buffer_mut()[(x, y)].set_symbol("▏").set_fg(color);
        }
    }
    for row in 0..=slots {
        for x in area.x..area.x + width {
            frame.buffer_mut()[(x, row_y(row))].set_style(
                Style::default()
                    .underlined()
                    .underline_color(DAY_LINE_COLOR),
            );
        }
    }
    if rows.is_empty() {
        line(
            frame,
            cell(0, row_y(0) + 1),
            "No open tasks — a to add",
            Style::default().dim(),
        );
    }
}

fn form_view(frame: &mut Frame, form: &Form, area: Rect) {
    if matches!(form.kind, Kind::Command) {
        command_view(frame, form, area);
        return;
    }
    let title = match &form.kind {
        Kind::Event { task: Some(_) } => "Block time for task",
        Kind::Event { .. } => "New event",
        Kind::Task { parent: Some(_) } => "New subtask",
        Kind::Task { .. } => "New task or group",
        Kind::GoToDate => "Go to date",
        Kind::Search => "Search titles",
        Kind::Command => unreachable!("command prompt is drawn separately"),
    };
    let popup = if matches!(form.kind, Kind::GoToDate | Kind::Search) {
        centered(area, 38, 12)
    } else {
        centered(area, 66, 25)
    };
    let inner = panel(frame, popup, title);
    let count = usize::from(inner.height.saturating_sub(6) / 3)
        .max(1)
        .min(form.fields.len());
    let first = (form.active + 1).saturating_sub(count);
    for (row, (index, field)) in form
        .fields
        .iter()
        .enumerate()
        .skip(first)
        .take(count)
        .enumerate()
    {
        let y = inner.y + row as u16 * 3;
        let active = index == form.active;
        line(
            frame,
            Rect::new(inner.x, y, inner.width, 1),
            field.label,
            if active {
                Style::default()
            } else {
                Style::default().dim()
            },
        );
        // Keep the end of long input visible; backspace removes whole Unicode scalars.
        let value = Line::from(field.value.clone());
        let overflow = value
            .width()
            .saturating_sub(usize::from(inner.width.saturating_sub(1)));
        frame.render_widget(
            Paragraph::new(value)
                .scroll((0, overflow.min(u16::MAX as usize) as u16))
                .style(if active {
                    Style::default().reversed()
                } else {
                    Style::default()
                }),
            Rect::new(inner.x, y + 1, inner.width, 1),
        );
        if active {
            let width = Line::from(field.value.clone())
                .width()
                .saturating_sub(overflow) as u16;
            frame.set_cursor_position((inner.x + width.min(inner.width.saturating_sub(1)), y + 1));
        }
    }
    if let Some(error) = &form.error {
        frame.render_widget(
            Paragraph::new(error.as_str())
                .style(Style::default().fg(Color::Red))
                .wrap(Wrap { trim: true }),
            Rect::new(inner.x, inner.bottom().saturating_sub(5), inner.width, 3),
        );
    }
    line(
        frame,
        Rect::new(inner.x, inner.bottom().saturating_sub(2), inner.width, 1),
        if matches!(form.kind, Kind::GoToDate | Kind::Search) {
            "Enter go · Ctrl-U clear"
        } else {
            "Tab next · Ctrl-U clear · Enter apply"
        },
        Style::default().dim(),
    );
    line(
        frame,
        Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1),
        "Esc discard this form",
        Style::default().dim(),
    );
}

fn command_view(frame: &mut Frame, form: &Form, area: Rect) {
    let row = Rect::new(area.x + 1, area.bottom() - 1, area.width - 2, 1);
    frame.render_widget(Clear, row);
    line(frame, Rect::new(row.x, row.y, 1, 1), ":", Style::default());
    let input = Rect::new(row.x + 1, row.y, row.width - 1, 1);
    let value = Line::from(form.fields[0].value.clone());
    let overflow = value.width().saturating_sub(usize::from(input.width - 1));
    let cursor = value.width().saturating_sub(overflow) as u16;
    frame.render_widget(
        Paragraph::new(value).scroll((0, overflow.min(u16::MAX as usize) as u16)),
        input,
    );
    frame.set_cursor_position((input.x + cursor, input.y));
    if let Some(error) = &form.error {
        let error_row = Rect::new(row.x, row.y - 1, row.width, 1);
        frame.render_widget(Clear, error_row);
        line(frame, error_row, error, Style::default().fg(Color::Red));
    }
}

fn help(frame: &mut Frame, area: Rect, scroll: u16) {
    let popup = centered(area, 74, 26);
    let inner = panel(frame, popup, "Keyboard · j/k scroll · Esc close");
    let lines = [
        (
            "h j k l / arrows",
            "Move through calendar cells / task rows",
        ),
        ("[ ] / PgUp PgDn", "Previous / next week"),
        ("w", "Next block's start"),
        ("b", "Current block's start; repeat for previous"),
        ("e", "Block end; repeat for next block's end"),
        ("0 / $ (calendar)", "First / last time cell of the day"),
        ("gg / G (tasks)", "First / last task"),
        ("h / l (tasks)", "Collapse/parent · expand/first child"),
        ("s (tasks)", "Add a subtask to the hovered group"),
        (
            "x (tasks)",
            "Complete/reopen task; :set show-completed true reveals finished tasks",
        ),
        ("T", "Go to today"),
        (
            "g (calendar)",
            "Enter a date; show its Sunday–Saturday week",
        ),
        (":", "Commands; :w saves all changes"),
        ("/", "Search titles; Enter jumps to a match"),
        ("n / N", "Next / previous search match"),
        ("t / Tab", "Switch calendar / tasks"),
        ("a", "Size new event with h/l; a/Enter details"),
        ("m", "Move event with h/j/k/l; m/Enter apply"),
        ("Space", "Stretch; h/l adjust; Space/Enter keep"),
        ("q", "Snap event to nearest grid boundaries"),
        ("n (no search)", "Cycle events overlapping the cell"),
        ("d", "Delete event/task; skip recurring occurrence"),
        ("u", "Undo one change, including each stretch"),
        ("o", "Edit event/task; recurring edits affect series"),
        ("A (tasks)", "Carry task to calendar; a places it"),
        ("r", "Reload files from disk"),
        ("Esc", "Exit interaction / cancel carrying"),
        ("ZZ", "Save all changes and exit"),
        ("ZQ / QQ", "Exit without saving"),
        ("Ctrl-C", "Exit any interaction without saving"),
    ];
    let mut text: Vec<Line> = lines
        .into_iter()
        .map(|(key, action)| {
            Line::from(vec![
                Span::styled(format!("{key:<20}"), Style::default()),
                Span::raw(action),
            ])
        })
        .collect();
    text.push(Line::from(""));
    text.push(Line::from(
        "Edits stay in memory until :w or ZZ. ZQ discards unsaved edits.",
    ));
    text.push(Line::from(
        "Form input appends; Ctrl-U clears a field. Esc discards.",
    ));
    text.push(Line::from(
        "Repeat in the creation form: daily, weekly, weekdays, monthly, yearly.",
    ));
    text.push(Line::from(
        "Repeat end: YYYY-MM-DD, 10 times, or blank to repeat forever.",
    ));
    text.push(Line::from(
        "m, Space and q edit one occurrence; d skips it. o edits the series.",
    ));
    text.push(Line::from(
        "Exceptions stay in the series file; its original schedule stays intact.",
    ));
    text.push(Line::from("Esc closes help."));
    frame.render_widget(
        Paragraph::new(text)
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        inner,
    );
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(2));
    let height = height.min(area.height.saturating_sub(2));
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn panel(frame: &mut Frame, area: Rect, title: &str) -> Rect {
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {title} "))
        .border_style(Style::default().dim())
        .style(Style::default());
    let inner = block.inner(area).inner(Margin::new(1, 1));
    frame.render_widget(block, area);
    inner
}

fn line(frame: &mut Frame, area: Rect, text: impl Into<String>, style: Style) {
    frame.render_widget(Paragraph::new(text.into()).style(style), area);
}

fn footer(frame: &mut Frame, area: Rect, text: String) {
    line(
        frame,
        Rect::new(
            area.x + 1,
            area.bottom() - 1,
            area.width.saturating_sub(2),
            1,
        ),
        text,
        Style::default(),
    );
}
