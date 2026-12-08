//! Shared palette indices and precomputed, static event-fill tones.

use ratatui::style::Color;

pub(crate) const EVENT_COLORS: [Color; 10] = [
    Color::Rgb(157, 96, 54), // #9D6036
    Color::Rgb(105, 80, 59), // #69503B
    Color::Rgb(178, 59, 43), // #B23B2B
    Color::Rgb(163, 90, 73), // #A35A49
    Color::Rgb(33, 26, 20),  // #211A14
    Color::Rgb(164, 77, 34), // #A44D22
    Color::Rgb(67, 56, 44),  // #43382C
    Color::Rgb(135, 49, 40), // #873128
    Color::Rgb(128, 96, 39), // #806027
    Color::Rgb(107, 57, 44), // #6B392C
];

/// Five very close tones: a matte wash, not a border, texture, or transparency.
/// Precomputed once; rendering only selects one color per column. Palette indices
/// and the flat swatches/month colors remain unchanged.
#[derive(Clone, Copy)]
pub(crate) struct EventFill([Color; 5]);

impl EventFill {
    pub(crate) const fn flat(color: Color) -> Self {
        Self([color; 5])
    }

    pub(crate) const fn tonal(color: Color) -> Self {
        const fn shift(color: Color, delta: i8) -> Color {
            match color {
                Color::Rgb(r, g, b) => Color::Rgb(
                    r.saturating_add_signed(delta),
                    g.saturating_add_signed(delta),
                    b.saturating_add_signed(delta),
                ),
                other => other,
            }
        }
        Self([
            shift(color, 6),
            shift(color, 3),
            color,
            shift(color, -3),
            shift(color, -6),
        ])
    }

    pub(crate) fn column(&self, column: u16, width: u16) -> Color {
        // Vertical bands, constant down the entire column. Narrow boxes retain
        // their base color rather than cramming a gradient into one/two cells.
        if width < 3 {
            self.0[2]
        } else {
            self.0[usize::from(column) * 4 / usize::from(width - 1)]
        }
    }
}

pub(crate) const EVENT_FILLS: [EventFill; 10] = {
    let mut fills = [EventFill::flat(Color::Reset); 10];
    let mut index = 0;
    while index < EVENT_COLORS.len() {
        fills[index] = EventFill::tonal(EVENT_COLORS[index]);
        index += 1;
    }
    fills
};
