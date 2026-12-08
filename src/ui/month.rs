//! Date-only month overview. Event editing stays in the detailed week grid.

use chrono::{Datelike, NaiveDate};
use ratatui::{Frame, layout::Rect, style::Style};

use super::{COLORS, CURSOR_COLOR, DAY_LINE_COLOR, QUARTER_LINE_COLOR, line, wrap_event_title};
use crate::{app::App, calendar::Month};

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect, today: Option<NaiveDate>) {
    let month = Month::containing(app.date);
    let (from, to) = month.range();
    let mut occurrences = match app.occurrences(from, to) {
        Ok(occurrences) => occurrences,
        Err(error) => {
            line(frame, area, format!("{error:#}"), Style::default());
            return;
        }
    };
    // Routine class/work colors stay in the shared occurrence cache, but do
    // not occupy month title slots or contribute to its overflow counts.
    occurrences.retain(|occurrence| {
        usize::from(app.store.events[occurrence.event_index].facts().color) % COLORS.len() > 1
    });
    line(
        frame,
        Rect::new(area.x, area.y, area.width, 1),
        app.date.format("%B %Y").to_string(),
        Style::default(),
    );
    let x = |column: u16| area.x + column * (area.width - 1) / 7;
    let y = |row: u16| area.y + 2 + row * (area.height - 3) / month.weeks;
    for (column, name) in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        .iter()
        .enumerate()
    {
        let column = column as u16;
        line(
            frame,
            Rect::new(x(column) + 1, area.y + 1, x(column + 1) - x(column) - 1, 1),
            *name,
            Style::default(),
        );
    }
    for cell in 0..month.weeks * 7 {
        let Some(date) = month.date_at(cell) else {
            continue;
        };
        let column = cell % 7;
        let row = cell / 7;
        let rect = Rect::new(
            x(column) + 1,
            y(row) + 1,
            x(column + 1) - x(column) - 1,
            y(row + 1) - y(row),
        );
        let mut style = Style::default();
        if date.month() != app.date.month() {
            style = style.dim();
        }
        if date == app.date {
            style = style.bg(CURSOR_COLOR);
            frame.buffer_mut().set_style(rect, style);
        }
        line(
            frame,
            Rect::new(rect.x, rect.y, rect.width, 1),
            format!(
                "{}{}",
                date.day(),
                if Some(date) == today { "*" } else { "" }
            ),
            style,
        );
        let events: Vec<_> = occurrences
            .iter()
            .filter(|event| event.occurrence.date == date)
            .collect();
        let capacity = usize::from(rect.height - 1);
        let shown = if events.len() > capacity {
            capacity.saturating_sub(1)
        } else {
            events.len()
        };
        for (index, occurrence) in events.iter().take(shown).enumerate() {
            let event = app.store.events[occurrence.event_index].facts();
            let title = wrap_event_title(&event.title, rect.width, 1)
                .pop()
                .unwrap_or_default();
            line(
                frame,
                Rect::new(rect.x, rect.y + 1 + index as u16, rect.width, 1),
                title,
                style.bg(COLORS[usize::from(event.color) % COLORS.len()]),
            );
        }
        if events.len() > shown {
            line(
                frame,
                Rect::new(rect.x, rect.y + rect.height - 1, rect.width, 1),
                format!("+{}", events.len() - shown),
                style,
            );
        }
    }
    // Shared, continuous rules; selection and event fills never spill into
    // adjacent dates. Like the week grid, horizontal rules use underline color.
    for column in 0..=7 {
        for row in y(0) + 1..=y(month.weeks) {
            frame.buffer_mut()[(x(column), row)]
                .set_symbol("▏")
                .set_fg(QUARTER_LINE_COLOR);
        }
    }
    for row in 0..=month.weeks {
        for column in area.x..area.right() {
            frame.buffer_mut()[(column, y(row))].set_style(
                Style::default()
                    .underlined()
                    .underline_color(DAY_LINE_COLOR),
            );
        }
    }
}
