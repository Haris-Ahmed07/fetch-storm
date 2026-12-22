//! Chart geometry and date formats of the History view.

/// Days on the chart, today included.
pub(super) const CHART_DAYS: usize = 30;
pub(super) const CHART_WIDTH: f64 = 600.0;
pub(super) const CHART_HEIGHT: f64 = 190.0;
/// The plot sits between the top label row and the date row at the bottom.
pub(super) const PLOT_TOP: f64 = 18.0;
pub(super) const PLOT_BOTTOM: f64 = 166.0;
pub(super) const BAR_GAP: f64 = 4.0;
/// A day with data keeps a visible bar even when it is tiny next to the busiest day.
pub(super) const MIN_BAR_HEIGHT: f64 = 2.0;
pub(super) const DATE_FORMAT: &str = "%Y-%m-%d";
pub(super) const DATE_TIME_FORMAT: &str = "%Y-%m-%d %H:%M";
pub(super) const SHORT_DATE_FORMAT: &str = "%b %-d";
pub(super) const PERCENT: f64 = 100.0;
pub(super) const OPEN_FOLDER_LABEL: &str = "Open folder";
