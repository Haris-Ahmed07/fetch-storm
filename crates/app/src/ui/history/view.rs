//! The History view: filters the entries and lays out the totals, chart and list.

use chrono::{DateTime, Local};
use dioxus::prelude::*;
use fetchstorm_core::model::HistoryEntry;

use super::chart::{format_day, CategoryBreakdown, DayChart};
use super::constants::{DATE_TIME_FORMAT, OPEN_FOLDER_LABEL};
use super::stats::{category_totals, daily_totals, entry_matches, entry_size, stats};
use crate::format::{average_text, format_bytes, took_text};
use crate::ui::components::icon::{Icon, DELETE, FOLDER, SEARCH};

/// The local finish time of an entry.
fn format_finished(unix_seconds: i64) -> String {
    DateTime::from_timestamp(unix_seconds, 0).map_or_else(
        || "-".to_owned(),
        |utc| {
            utc.with_timezone(&Local)
                .format(DATE_TIME_FORMAT)
                .to_string()
        },
    )
}

/// Renders the totals, the chart and the list of finished downloads.
#[component]
pub fn HistoryView(
    entries: Vec<HistoryEntry>,
    on_open_folder: EventHandler<i64>,
    on_remove: EventHandler<i64>,
) -> Element {
    let mut query = use_signal(String::new);
    let today = Local::now().date_naive();
    let totals = stats(&entries);
    let days = daily_totals(&entries, today);
    let categories = category_totals(&entries);
    let visible: Vec<&HistoryEntry> = entries
        .iter()
        .filter(|e| entry_matches(e, &query.read()))
        .collect();
    let busiest_text = totals.busiest.map_or_else(
        || "-".to_owned(),
        |d| format!("{} ({})", format_day(d.date), format_bytes(d.bytes)),
    );

    rsx! {
        section { class: "history", aria_label: "Download history",
            header { class: "header",
                div { class: "header-title",
                    h1 { class: "view-title", "History" }
                    span { class: "view-count", "{entries.len()}" }
                }
                label { class: "search",
                    Icon { path: SEARCH, size: 16 }
                    input {
                        class: "search-input",
                        r#type: "search",
                        aria_label: "Search history by file name or link",
                        placeholder: "Search name or link",
                        spellcheck: "false",
                        value: "{query}",
                        oninput: move |event| query.set(event.value()),
                        onkeydown: move |event| {
                            if event.key() == Key::Escape {
                                query.set(String::new());
                            }
                        },
                    }
                }
            }
            div { class: "history-body",
                dl { class: "stat-cards",
                    div { class: "stat-card",
                        dt { "Total downloaded" }
                        dd { "{format_bytes(totals.total_bytes)}" }
                    }
                    div { class: "stat-card",
                        dt { "Files" }
                        dd { "{totals.files}" }
                    }
                    div { class: "stat-card",
                        dt { "Busiest day" }
                        dd { "{busiest_text}" }
                    }
                }
                div { class: "chart-grid",
                    DayChart { days }
                    CategoryBreakdown { categories }
                }
                if visible.is_empty() {
                    p { class: "history-empty",
                        if entries.is_empty() {
                            "Finished downloads will show here."
                        } else {
                            "Nothing matches your search."
                        }
                    }
                } else {
                    ul { class: "history-list", aria_label: "Finished downloads",
                        for entry in visible {
                            HistoryRow {
                                key: "{entry.download.id}",
                                entry: entry.clone(),
                                on_open_folder,
                                on_remove,
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Renders one finished download.
#[component]
fn HistoryRow(
    entry: HistoryEntry,
    on_open_folder: EventHandler<i64>,
    on_remove: EventHandler<i64>,
) -> Element {
    let id = entry.download.id;
    let name = entry.download.file_name.clone();
    let folder = entry.download.save_dir.display().to_string();
    rsx! {
        li { class: "history-row",
            div { class: "row-body",
                span { class: "row-name", title: "{name}", "{name}" }
                span { class: "history-meta",
                    span { class: "history-size", "{format_bytes(entry_size(&entry))}" }
                    span { "{format_finished(entry.finished_at)}" }
                    if let Some(took) = took_text(entry.download.active_secs) {
                        span { "{took}" }
                    }
                    if let Some(average) = average_text(entry_size(&entry), entry.download.active_secs) {
                        span { "{average}" }
                    }
                    span { class: "history-folder", title: "{folder}", "{folder}" }
                }
            }
            div { class: "history-actions",
                button {
                    class: "btn btn-small",
                    r#type: "button",
                    aria_label: "{OPEN_FOLDER_LABEL}: {name}",
                    onclick: move |_| on_open_folder.call(id),
                    Icon { path: FOLDER, size: 14 }
                    "Open folder"
                }
                button {
                    class: "btn btn-small",
                    r#type: "button",
                    title: "Removes the row only. The file stays on the disk.",
                    aria_label: "Remove from history: {name}",
                    onclick: move |_| on_remove.call(id),
                    Icon { path: DELETE, size: 14 }
                    "Remove from history"
                }
            }
        }
    }
}
