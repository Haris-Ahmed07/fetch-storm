//! Types of the History view.

use chrono::NaiveDate;

/// Bytes downloaded on one local day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DayTotal {
    pub(super) date: NaiveDate,
    pub(super) bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Stats {
    pub(super) total_bytes: u64,
    pub(super) files: usize,
    /// The day with the most bytes, over the whole history.
    pub(super) busiest: Option<DayTotal>,
}

/// One bar: x, y, width and height in chart units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BarShape {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}
