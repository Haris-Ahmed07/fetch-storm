//! The list of rows, or the empty state when there is nothing to show.

use std::collections::HashMap;

use dioxus::prelude::*;
use fetchstorm_core::engine::ProgressEvent;
use fetchstorm_core::model::Download;

use super::constants::{
    EMPTY_HINT, EMPTY_TITLE, MENU_FLIP_FROM_END, NO_MATCH_HINT, NO_MATCH_TITLE,
};
use super::row::DownloadRow;
use super::types::RowActions;

/// Renders the rows, or the empty state when no download matches.
#[component]
pub fn DownloadList(
    downloads: Vec<Download>,
    /// True when the library holds downloads, so an empty list means the filter hid them.
    has_any: bool,
    live: Signal<HashMap<i64, ProgressEvent>>,
    selected: Signal<Option<i64>>,
    actions: RowActions,
    on_add: EventHandler<()>,
) -> Element {
    if downloads.is_empty() {
        let (title, hint) = if has_any {
            (NO_MATCH_TITLE, NO_MATCH_HINT)
        } else {
            (EMPTY_TITLE, EMPTY_HINT)
        };
        return rsx! {
            section { class: "list-area empty",
                div { class: "empty-state",
                    EmptyIllustration {}
                    p { class: "empty-title", "{title}" }
                    p { class: "empty-hint", "{hint}" }
                    if !has_any {
                        button {
                            class: "btn btn-primary",
                            r#type: "button",
                            onclick: move |_| on_add.call(()),
                            span { class: "plus", aria_hidden: "true", "+" }
                            "Add links"
                        }
                    }
                }
            }
        };
    }
    let total = downloads.len();
    rsx! {
        // Clicking empty space below the rows clears the selection.
        section { class: "list-area", onclick: move |_| selected.set(None),
            ul { class: "rows", role: "list",
                for (index, download) in downloads.into_iter().enumerate() {
                    DownloadRow {
                        key: "{download.id}",
                        flip_menu: index >= MENU_FLIP_FROM_END && index + MENU_FLIP_FROM_END >= total,
                        progress: live.read().get(&download.id).cloned(),
                        download,
                        selected,
                        actions,
                    }
                }
            }
        }
    }
}

/// A tray with an arrow dropping in. Decorative, the text below it says the same.
#[component]
fn EmptyIllustration() -> Element {
    rsx! {
        svg {
            class: "empty-art",
            width: "96",
            height: "96",
            view_box: "0 0 96 96",
            fill: "none",
            "aria-hidden": "true",
            circle { cx: "48", cy: "48", r: "44", class: "art-ring" }
            path {
                class: "art-tray",
                d: "M24 52v14a4 4 0 0 0 4 4h40a4 4 0 0 0 4-4V52M24 52h14l3 6h14l3-6h14",
            }
            path { class: "art-arrow", d: "M48 24v26M38 41l10 10 10-10" }
        }
    }
}
