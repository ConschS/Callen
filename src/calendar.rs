//! Calendar view choices and pure date/time geometry.

use chrono::{Datelike, Days, NaiveDate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarView {
    Week,
    Month,
}

/// Exact half-open minute spans occupied by at least two events. Touching
/// endpoints are not overlaps. Merge adjacent conflict spans, including chains
/// and nested events, without changing any event's allocation or times.
pub fn overlapping_spans(
    spans: impl IntoIterator<Item = std::ops::Range<u16>>,
) -> Vec<std::ops::Range<u16>> {
    let mut edges = Vec::new();
    for span in spans {
        if span.start < span.end {
            edges.push((span.start, 1_i32));
            edges.push((span.end, -1_i32));
        }
    }
    edges.sort_unstable();
    let mut result: Vec<std::ops::Range<u16>> = Vec::new();
    let mut active = 0;
    let mut previous = 0;
    for (minute, delta) in edges {
        if active > 1 && previous < minute {
            if let Some(last) = result.last_mut().filter(|last| last.end == previous) {
                last.end = minute;
            } else {
                result.push(previous..minute);
            }
        }
        active += delta;
        previous = minute;
    }
    result
}

/// A Sunday-first month padded to complete weeks. The selected date owns the
/// displayed month; there is no second cursor or independently scrolling month.
pub struct Month {
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub weeks: u16,
    leading: u32,
}

impl Month {
    pub fn containing(date: NaiveDate) -> Self {
        let first = date.with_day(1).unwrap();
        let last = (28..=31).rev().find_map(|day| date.with_day(day)).unwrap();
        let leading = first.weekday().num_days_from_sunday();
        Self {
            first,
            last,
            weeks: (leading + last.day()).div_ceil(7) as u16,
            leading,
        }
    }

    /// Out-of-range padding at Chrono's limits is blank, never wrapped.
    pub fn date_at(&self, cell: u16) -> Option<NaiveDate> {
        if cell >= self.weeks * 7 {
            return None;
        }
        let offset = i64::from(cell) - i64::from(self.leading);
        if offset < 0 {
            self.first
                .checked_sub_days(Days::new(offset.unsigned_abs()))
        } else {
            self.first.checked_add_days(Days::new(offset as u64))
        }
    }

    pub fn range(&self) -> (NaiveDate, NaiveDate) {
        (
            self.date_at(0).unwrap_or(NaiveDate::MIN),
            self.date_at(self.weeks * 7 - 1).unwrap_or(NaiveDate::MAX),
        )
    }
}
