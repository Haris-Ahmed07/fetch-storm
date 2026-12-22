//! The status bar: counts, total speed and tool status.

use dioxus::prelude::*;
use fetchstorm_core::model::{Download, Status};

use crate::format::format_speed;

/// How many downloads have the status.
fn count_with_status(downloads: &[Download], status: Status) -> usize {
    downloads.iter().filter(|d| d.status == status).count()
}

/// Renders the counts, the total speed and the tool status at the bottom.
#[component]
pub fn StatusBar(
    downloads: Vec<Download>,
    total_speed: u64,
    yt_dlp_found: bool,
    clipboard_watch: bool,
    /// Text such as "on, starts 02:00", when a schedule is active.
    scheduler: Option<String>,
) -> Element {
    let speed_text = format_speed(total_speed);
    let active = count_with_status(&downloads, Status::Downloading);
    let queued = count_with_status(&downloads, Status::Queued);
    let clipboard_text = if clipboard_watch { "on" } else { "off" };
    let (engine_class, engine_text) = if yt_dlp_found {
        ("ok", "yt-dlp found")
    } else {
        ("warn", "yt-dlp not found")
    };

    rsx! {
        footer { class: "status-bar",
            span {
                "Total speed: "
                b { class: "val", "{speed_text}" }
            }
            span {
                "Active: "
                b { class: "val", "{active}" }
            }
            span {
                "Queue: "
                b { class: "val", "{queued}" }
            }
            span { class: "spacer" }
            // Optional items drop out first in narrow windows.
            if let Some(text) = scheduler {
                span { class: "sb-optional", "Scheduler: {text}" }
            }
            span { class: "sb-optional", "Clipboard watch: {clipboard_text}" }
            span { class: "{engine_class}", "Engines: {engine_text}" }
        }
    }
}
