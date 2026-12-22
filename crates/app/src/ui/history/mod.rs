//! The History view: finished downloads, a few totals and a chart of the last 30 days.

mod chart;
mod constants;
mod stats;
#[cfg(test)]
mod test_support;
mod types;
mod view;

pub use view::HistoryView;
