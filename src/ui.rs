//! Ratatui views. Calendar days keep one event lane regardless of overlaps.

mod month;

use chrono::{Days, Local, NaiveDate, NaiveDateTime, Timelike};
use ratatui::{
    Frame,
    layout::{Alignment, Margin, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    app::{App, Boundary, Mode, Screen},
    calendar::{CalendarView, overlapping_spans},
    form::{Field, Form, Kind},
    model::{Time, format_duration},
    palette::{EVENT_COLORS as COLORS, EVENT_FILLS, EventFill},
    text_input::{EditMode, Editor},
};

const OVERDUE_COLOR: Color = Color::Rgb(204, 36, 29);

const CURSOR_COLOR: Color = Color::Indexed(237);
const HOUR_LINE_COLOR: Color = Color::Indexed(244);
const QUARTER_LINE_COLOR: Color = Color::Indexed(238);
const DAY_LINE_COLOR: Color = Color::Indexed(243);
const NOW_COLOR: Color = Color::Indexed(109);
const OVERLAP_COLOR: Color = Color::Rgb(255, 255, 255);

pub fn draw(frame: &mut Frame, app: &App) {
    draw_at(frame, app, Local::now().naive_local());
}

/// One clock snapshot per frame; explicit time also makes rendering testable.
pub fn draw_at(frame: &mut Frame, app: &App, now: NaiveDateTime) {
    let now = Some((now.date(), Time((now.hour() * 60 + now.minute()) as u16)));
    let today = now.map(|(date, _)| date);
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
        Screen::Calendar => match app.calendar_view {
            CalendarView::Week => calendar(frame, app, content, now),
            CalendarView::Month => month::draw(frame, app, content, today),
        },
        Screen::Tasks => tasks(frame, app, content, today),
    }
    if app.store.has_unsaved_changes() {
        // Use the existing right margin: no status bar or displaced header text.
        line(
            frame,
            Rect::new(area.right() - 1, content.y, 1, 1),
            "•",
            Style::default().fg(HOUR_LINE_COLOR),
        );
    }
    match &app.mode {
        Mode::Browse => {
            let mut details = Vec::new();
            let mut off_grid_hint = false;
            if app.screen == Screen::Calendar
                && let Some(hovered) = app.hovered_occurrence()
            {
                let event = &hovered.occurrence;
                let candidates = app.cell_occurrences();
                if candidates.len() > 1 {
                    let position = candidates
                        .iter()
                        .position(|item| item == &hovered)
                        .unwrap_or(0)
                        + 1;
                    let overlaps = overlapping_spans(candidates.iter().map(|item| {
                        item.occurrence.start.0.max(app.time.0)
                            ..item
                                .occurrence
                                .end
                                .0
                                .min(app.time.0 + app.config.slot_minutes)
                    }));
                    let label = if overlaps.is_empty() {
                        "Cell"
                    } else {
                        "Overlap"
                    };
                    details.push(format!(
                        "{label} {position}/{} · c cycle · {}–{} · {}",
                        candidates.len(),
                        event.start,
                        event.end,
                        app.store.events[hovered.event_index].facts().title
                    ));
                } else if !event.start.0.is_multiple_of(app.config.slot_minutes)
                    || !event.end.0.is_multiple_of(app.config.slot_minutes)
                {
                    details.push(format!("{}–{}", event.start, event.end));
                    off_grid_hint = true;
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
                if off_grid_hint
                    && details.len() == 1
                    && app.carried_task.is_none()
                    && app.search_query().is_none()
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
            format!("{start}–{end} · h/l size left/right · a/Enter details · Esc cancel"),
        ),
        Mode::Schedule { start, end, sizing } => {
            let title = app
                .store
                .tasks
                .iter()
                .find(|task| Some(&task.link()) == app.carried_task.as_ref())
                .map_or("Task", |task| task.facts().title.as_str());
            let action = if *sizing {
                "h/l size · Space move"
            } else {
                "h/j/k/l move · Space resize"
            };
            footer(
                frame,
                area,
                format!(
                    "{title} · {start}–{end} · {action} · Enter place · o details · Esc cancel"
                ),
            );
        }
        Mode::Stretch { path, boundary, .. } => {
            let edge = match boundary {
                Boundary::Start => "start",
                Boundary::End => "end",
            };
            let record = app.store.events.iter().find(|event| &event.path == path);
            let series = if record.is_some_and(|event| event.facts().is_recurring()) {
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
            let kind = if series.is_some_and(|event| event.facts().is_recurring()) {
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
        // A terminal cannot split a text row between days. All painters and
        // rules share this exact, seven-row-multiple extent.
        let height = area.height.saturating_sub(4) / 7 * 7;
        Self {
            x: area.x + 10,
            y: area.y + 3,
            column_step: 2,
            height,
            // Fit the actual frame even before App has handled a resize.
            columns: columns.min(area.width.saturating_sub(11) / 2),
            days: 7,
        }
    }

    fn row_y(&self, day: u16) -> u16 {
        self.y + day * (self.height / self.days)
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
        fill: &EventFill,
    ) -> Rect {
        // Map minutes to half-character positions, rather than expanding to
        // whole grid slots. Standard half blocks work with default/transparent
        // backgrounds and need no reversed colors. Keep tiny events visible.
        let units = self.column_step * 2;
        let (left, right) = self.event_bounds(minutes.clone(), view.clone(), step);
        let top = self.row_y(day) + 1;
        let height = self.row_y(day + 1) - self.row_y(day);
        // Paint vertical cuts: one tone per column, unchanged down the block.
        // Use coordinate-checked writes rather than raw buffer slices so a fill
        // cannot spill into another row or outside the grid.
        let first_column = left / 2;
        let last_column = right.div_ceil(2);
        for column in first_column..last_column {
            let color = fill.column(column - first_column, last_column - first_column);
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

    /// Shared half-character bounds for fills and title occlusion.
    fn event_bounds(
        &self,
        minutes: std::ops::Range<u16>,
        view: std::ops::Range<u16>,
        step: u16,
    ) -> (u16, u16) {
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
        (left, right)
    }

    fn event_cover(
        &self,
        minutes: std::ops::Range<u16>,
        view: std::ops::Range<u16>,
        step: u16,
    ) -> std::ops::Range<u16> {
        let edge = u16::from((minutes.end.min(view.end) - view.start).is_multiple_of(step));
        let (left, right) = self.event_bounds(minutes, view, step);
        self.x + left / 2..self.x + right.div_ceil(2) + edge
    }

    fn time_rule_style(&self, column: u16, start: u16, step: u16) -> Style {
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
                .set_style(self.time_rule_style(column, start, step));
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

fn calendar(frame: &mut Frame, app: &App, area: Rect, now: Option<(NaiveDate, Time)>) {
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
    let end = start + grid.columns * step;
    let mut label_end = 0;
    for column in 0..grid.columns {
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
        let mut spans: Vec<_> = indices
            .iter()
            .map(|item| item.occurrence.start.0.max(start)..item.occurrence.end.0.min(end))
            .collect();
        let mut titles: Vec<(&str, Rect, std::ops::Range<u16>)> = Vec::new();
        for occurrence in &indices {
            let event = app.store.events[occurrence.event_index].facts();
            let title_area = grid.paint_event(
                frame,
                day,
                occurrence.occurrence.start.0..occurrence.occurrence.end.0,
                start..end,
                step,
                &EVENT_FILLS[usize::from(event.color) % EVENT_FILLS.len()],
            );
            titles.push((
                &event.title,
                title_area,
                grid.event_cover(
                    occurrence.occurrence.start.0..occurrence.occurrence.end.0,
                    start..end,
                    step,
                ),
            ));
        }
        if let Some(preview) = &moving {
            for target in preview.occurrences.iter().filter(|target| {
                target.date == date && target.start.0 < end && target.end.0 > start
            }) {
                spans.push(target.start.0.max(start)..target.end.0.min(end));
                let title_area = grid.paint_event(
                    frame,
                    day,
                    target.start.0..target.end.0,
                    start..end,
                    step,
                    &EventFill::flat(CURSOR_COLOR),
                );
                titles.push((
                    &app.store.events[preview.event_index].facts().title,
                    title_area,
                    grid.event_cover(target.start.0..target.end.0, start..end, step),
                ));
            }
        }
        if date == app.date
            && let Mode::Place {
                start: draft_start,
                end: draft_end,
            }
            | Mode::Schedule {
                start: draft_start,
                end: draft_end,
                ..
            } = app.mode
            && draft_start.0 < end
            && draft_end.0 > start
        {
            spans.push(draft_start.0.max(start)..draft_end.0.min(end));
            let preview = grid.paint_event(
                frame,
                day,
                draft_start.0..draft_end.0,
                start..end,
                step,
                &EventFill::flat(CURSOR_COLOR),
            );
            let title = if matches!(app.mode, Mode::Schedule { .. }) {
                app.store
                    .tasks
                    .iter()
                    .find(|task| Some(&task.link()) == app.carried_task.as_ref())
                    .map_or("Task", |task| task.facts().title.as_str())
            } else {
                "New event"
            };
            titles.push((
                title,
                preview,
                grid.event_cover(draft_start.0..draft_end.0, start..end, step),
            ));
        }
        // Paint labels only into their largest unobscured fragment. Otherwise a
        // later block or preview can leave misleading pieces of the lower title.
        for (index, (title, area, _)) in titles.iter().enumerate() {
            let covers = titles[index + 1..]
                .iter()
                .map(|(_, _, cover)| cover.clone());
            event_title(
                frame,
                title,
                visible_title_area(*area, covers),
                Style::default(),
            );
        }
        if date == app.date && (start..end).contains(&app.time.0) {
            let column = (app.time.0 - start) / step;
            let cell = grid.fill_area(day, column, column);
            grid.paint_fill(frame, cell, CURSOR_COLOR, false);
        }
        // A real overlap makes the entire containing time cell white, not just
        // its fractional intersection. Paint after the cursor so hovering or
        // cycling cannot hide the conflict. Keep titles and boundary strokes.
        for span in overlapping_spans(spans) {
            let first = (span.start - start) / step;
            let last = (span.end - 1 - start) / step;
            let rect = grid.fill_area(day, first, last);
            grid.paint_fill(frame, rect, OVERLAP_COLOR, false);
            for y in rect.y..rect.bottom() {
                for x in rect.x..rect.right() {
                    let cell = &mut frame.buffer_mut()[(x, y)];
                    match cell.symbol() {
                        "▏" => (), // Preserve hour/quarter-hour brightness.
                        "▌" | "▐" => {
                            cell.set_fg(OVERLAP_COLOR);
                        }
                        _ => {
                            cell.set_fg(Color::Rgb(0, 0, 0));
                        }
                    }
                }
            }
        }
    }
    grid.draw_day_lines(frame);
    if let Some((date, time)) = now {
        let minute = time.0 / 15 * 15; // Start of the current quarter-hour, never a future slot.
        if (first_date..=last_date).contains(&date) && (start..end).contains(&minute) {
            let day = (date - first_date).num_days() as u16;
            let column = (minute - start) / step;
            let cell = grid.cell(day, column);
            // The header gap and underline plane leave event titles, partial
            // edges and cursor backgrounds intact, even at minimum height.
            line(
                frame,
                Rect::new(cell.x, area.y + 1, 1, 1),
                "▾",
                Style::default().fg(NOW_COLOR),
            );
            for x in cell.x..cell.right() {
                frame.buffer_mut()[(x, cell.bottom() - 1)]
                    .set_style(Style::default().underlined().underline_color(NOW_COLOR));
            }
        }
    }
}

fn visible_title_area(area: Rect, covers: impl Iterator<Item = std::ops::Range<u16>>) -> Rect {
    let mut fragments: Vec<_> = std::iter::once(area.x..area.right()).collect();
    for cover in covers {
        fragments = fragments
            .into_iter()
            .flat_map(|fragment| {
                if cover.end <= fragment.start || cover.start >= fragment.end {
                    vec![fragment]
                } else {
                    let mut remaining = Vec::new();
                    if fragment.start < cover.start {
                        remaining.push(fragment.start..cover.start);
                    }
                    if cover.end < fragment.end {
                        remaining.push(cover.end..fragment.end);
                    }
                    remaining
                }
            })
            .collect();
    }
    let Some(fragment) = fragments
        .into_iter()
        .max_by_key(|span| span.end - span.start)
    else {
        return Rect::new(area.x, area.y, 0, area.height);
    };
    Rect::new(
        fragment.start,
        area.y,
        fragment.end - fragment.start,
        area.height,
    )
}

fn event_title(frame: &mut Frame, title: &str, area: Rect, style: Style) {
    let area = area.intersection(frame.area());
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

fn tasks(frame: &mut Frame, app: &App, area: Rect, today: Option<NaiveDate>) {
    let rows = app.task_rows();
    let forest = app.store.task_forest();
    let summaries = forest.summaries(&app.store);
    line(
        frame,
        Rect::new(area.x, area.y, area.width, 1),
        "Tasks",
        Style::default(),
    );
    let height = area.height.saturating_sub(2);
    // Keep breathing room except on short terminals, then use every whole row
    // that fits rather than hiding tasks behind an arbitrary viewport cap.
    let row_height = (height / 12).clamp(1, 2);
    let slots = usize::from(height / row_height);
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
    let top = area.y + 2;
    let row_y = |row: usize| top + row as u16 * row_height;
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
        let y = row_y(row);
        if index == app.task_index {
            frame.render_widget(
                Block::default().style(Style::default().bg(CURSOR_COLOR)),
                Rect::new(area.x, row_y(row), width, row_height),
            );
        }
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
            } else if column == 3
                && deadline
                    .zip(today)
                    .is_some_and(|(date, today)| date < today)
            {
                Style::default().fg(OVERDUE_COLOR)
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
        for y in top - 1..row_y(slots) {
            frame.buffer_mut()[(x, y)].set_symbol("▏").set_fg(color);
        }
    }
    for row in 0..=slots {
        let y = row_y(row) - 1;
        for x in area.x..area.x + width {
            frame.buffer_mut()[(x, y)].set_style(Style::default().underlined().underline_color(
                if y == top - 1 {
                    DAY_LINE_COLOR
                } else {
                    QUARTER_LINE_COLOR
                },
            ));
        }
    }
    if rows.is_empty() {
        line(
            frame,
            cell(0, row_y(0)),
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
    let title = format!("{title} · {}", form.editor.mode.label());
    let inner = panel(frame, popup, &title);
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
        text_input(
            frame,
            field,
            active.then_some(form.editor.as_ref()),
            Rect::new(inner.x, y + 1, inner.width, 1),
        );
        if matches!(form.kind, Kind::Event { .. }) && index == 7 {
            let swatches = Line::from(
                COLORS
                    .iter()
                    .enumerate()
                    .map(|(index, color)| {
                        Span::styled(format!(" {index} "), Style::default().bg(*color))
                    })
                    .collect::<Vec<_>>(),
            );
            frame.render_widget(swatches, Rect::new(inner.x, y + 2, inner.width, 1));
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
            "Enter go · Ctrl-U clear (Insert)"
        } else {
            "Tab next · Ctrl-U clear (Insert) · Enter apply"
        },
        Style::default().dim(),
    );
    line(
        frame,
        Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1),
        match form.editor.mode {
            EditMode::Insert => "Esc normal · Esc again discards",
            EditMode::Visual | EditMode::Replace => "Esc normal",
            EditMode::Normal => "i/a insert · h/l w/b/e 0/$ · j/k fields · Esc discard",
        },
        Style::default().dim(),
    );
}

/// Scroll relative to the editing cursor, not the end of the field.
fn text_input(frame: &mut Frame, field: &Field, editor: Option<&Editor>, area: Rect) {
    if area.width == 0 {
        return;
    }
    // The terminal owns the mode-shaped caret, including on an empty field.
    // Only actual Visual selections use reversed cells; a second software
    // cursor can invert the hardware block away on some terminals.
    let selection = editor.and_then(|editor| editor.selection(&field.value));
    let spans = field
        .value
        .graphemes(true)
        .enumerate()
        .map(|(index, grapheme)| {
            let selected = selection
                .as_ref()
                .is_some_and(|range| range.contains(&index));
            Span::styled(
                grapheme,
                if selected {
                    Style::default().reversed()
                } else {
                    Style::default()
                },
            )
        })
        .collect::<Vec<_>>();
    let column = editor.map_or(0, |editor| {
        Line::from(&field.value[..editor.byte_cursor(&field.value)]).width()
    });
    let overflow = column.saturating_sub(usize::from(area.width.saturating_sub(1)));
    frame.render_widget(
        Paragraph::new(Line::from(spans)).scroll((0, overflow.min(u16::MAX as usize) as u16)),
        area,
    );
    if editor.is_some() {
        frame.set_cursor_position((area.x + (column - overflow) as u16, area.y));
    }
}

fn command_view(frame: &mut Frame, form: &Form, area: Rect) {
    let row = Rect::new(area.x + 1, area.bottom() - 1, area.width - 2, 1);
    frame.render_widget(Clear, row);
    line(frame, Rect::new(row.x, row.y, 1, 1), ":", Style::default());
    let input = Rect::new(row.x + 1, row.y, row.width - 1, 1);
    text_input(frame, &form.fields[0], Some(&form.editor), input);
    let hint_row = Rect::new(row.x, row.y - 1, row.width, 1);
    frame.render_widget(Clear, hint_row);
    line(
        frame,
        hint_row,
        format!(
            "{} · Enter apply · Esc normal/cancel",
            form.editor.mode.label()
        ),
        Style::default().dim(),
    );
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
        (
            "J / K (Shift)",
            "Down / up one week in calendar or move preview",
        ),
        ("M / W (Shift)", "Month overview / detailed week"),
        ("h/l, j/k (month)", "Previous/next day, next/previous week"),
        (
            "o/O/Enter (month)",
            "Open selected date in week; a starts placement",
        ),
        (
            "[ ] / PgUp PgDn",
            "Previous / next week; in month, previous / next month",
        ),
        ("w", "Next block's start"),
        ("b", "Current block's start; repeat for previous"),
        ("e", "Block end; repeat for next block's end"),
        ("0 / $ (calendar)", "First / last time cell of the day"),
        ("gg / G (tasks)", "First / last task"),
        ("h / l (tasks)", "Collapse/parent · toggle group"),
        ("s (tasks)", "Add a subtask to the hovered group"),
        (
            "x (tasks)",
            "Complete/reopen task; :set show-completed true reveals finished tasks",
        ),
        ("T", "Go to today"),
        (
            "g (calendar)",
            "Enter a date; keep the current calendar view",
        ),
        (":", "Commands; :w saves all changes"),
        ("/", "Search titles; Enter jumps to a match"),
        ("n / N", "Next / previous search match"),
        ("t / Tab", "Switch calendar / tasks"),
        ("a", "Size event left/right with h/l; a/Enter details"),
        ("m", "Move event with h/j/k/l; m/Enter apply"),
        ("Space", "Stretch; h/l adjust; Space/Enter keep"),
        ("q", "Snap event to nearest grid boundaries"),
        (
            "c / n (no search)",
            "Cycle events in the cell; c also works during search",
        ),
        (
            "White time cells",
            "Overlapping times; hover and c to inspect each event",
        ),
        (
            "d / D (tasks)",
            "Delete task and descendants; u restores all",
        ),
        ("d (calendar)", "Delete event; skip recurring occurrence"),
        ("u", "Undo one change, including each stretch"),
        ("Ctrl-R", "Redo the last undone change"),
        ("o", "Edit event/task; recurring edits affect series"),
        (
            "A (tasks)",
            "Preview remaining task time in week; Enter places",
        ),
        (
            "Task preview",
            "h/j/k/l move; Space toggles h/l sizing; o details",
        ),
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
        "• at top right means unsaved changes; :w or ZZ saves, ZQ discards.",
    ));
    text.push(Line::from(
        "Text: Insert initially; Esc Normal, Esc again cancels. i/I/a/A insert.",
    ));
    text.push(Line::from(
        "Normal: h/l w/b/e 0/^/$ · d/c/y + motion · dd/cc/yy · x/D/C · r · v · p/P.",
    ));
    text.push(Line::from(
        "Objects: diw/ciw/yiw · daw/diW/daW · di\"/ci'/di` · ci(/da[/yi{/di<.",
    ));
    text.push(Line::from(
        "Counts/Visual: d2aw, 2di(, viw, vi(. Find: f/F/t/T, ;/, repeat, % pairs.",
    ));
    text.push(Line::from(
        "Clipboard: p/P paste after/before cursor; yy/yiw/y motions copy outside Callen.",
    ));
    text.push(Line::from(
        "Text undo: u / Ctrl-R redo. Tab/Shift-Tab fields; Normal j/k also switches.",
    ));
    text.push(Line::from(
        "Event color: choose 0–9 in the creation form; swatches show the palette.",
    ));
    text.push(Line::from(
        "Repeat in forms and Markdown: daily, weekly, weekdays, monthly, yearly.",
    ));
    text.push(Line::from(
        "Markdown: repeat: weekly; repeat_end: 10 times (or YYYY-MM-DD; optional).",
    ));
    text.push(Line::from(
        "In week view: m, Space and q edit one occurrence; d skips it. o edits the series.",
    ));
    text.push(Line::from(
        "Exceptions stay in the series file; its original schedule stays intact.",
    ));
    text.push(Line::from(
        "Month omits colors 0/1 from titles/counts; week and task allocation keep them.",
    ));
    text.push(Line::from(
        "Month selects dates, not events. Search and w/b/e open a match in week view.",
    ));
    text.push(Line::from(
        "▾ above time and a matching underline on today mark the current 15-minute slot.",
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
