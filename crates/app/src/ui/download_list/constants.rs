//! Texts and limits of the download list.

use fetchstorm_core::model::Priority;

pub(super) const EMPTY_TITLE: &str = "No downloads yet";
pub(super) const EMPTY_HINT: &str = "Add a link, or drop one into the window.";
pub(super) const NO_MATCH_TITLE: &str = "Nothing matches";
pub(super) const NO_MATCH_HINT: &str = "Try another search or pick a different filter.";
pub(super) const NOT_AVAILABLE: &str = "-";
pub(super) const CHECKSUM_OK_TEXT: &str = "Checksum OK";
pub(super) const PRIORITIES: [(Priority, &str); 3] = [
    (Priority::High, "High"),
    (Priority::Normal, "Normal"),
    (Priority::Low, "Low"),
];
/// Rows this close to the end open their menu upward, so it is not cut off by the list edge.
pub(super) const MENU_FLIP_FROM_END: usize = 3;
