//! Types of the download list.

use dioxus::prelude::*;
use fetchstorm_core::model::Priority;

/// What a row can ask for. Stop acts like pause and retry like resume, until
/// downloads need a separate stopped state.
#[derive(Clone, Copy, PartialEq)]
pub struct RowActions {
    pub pause: EventHandler<i64>,
    pub resume: EventHandler<i64>,
    pub delete: EventHandler<i64>,
    pub show_folder: EventHandler<i64>,
    pub priority: EventHandler<(i64, Priority)>,
    pub copy_sha256: EventHandler<i64>,
    pub refresh_link: EventHandler<i64>,
}
