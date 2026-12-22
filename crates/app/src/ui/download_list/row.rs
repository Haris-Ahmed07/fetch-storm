//! One download row and its action buttons and menu.

use dioxus::prelude::*;
use fetchstorm_core::engine::ProgressEvent;
use fetchstorm_core::model::{Download, Priority, Status};

use super::constants::PRIORITIES;
use super::labels::{
    can_copy_sha256, can_pause, can_refresh_link, engine_label, priority_label, row_stats,
    shows_bar, size_text, status_class, status_line, status_text_class,
};
use super::types::RowActions;
use crate::format::{average_text, progress_percent, took_text};
use crate::ui::components::file_kind::FileKind;
use crate::ui::components::icon::{
    Icon, CHECK, COPY, DELETE, FOLDER, LINK, MORE, PAUSE, RESUME, RETRY, STOP,
};
use crate::ui::components::icon_button::IconButton;

/// Renders one download with its progress, actions and menu.
#[component]
pub(super) fn DownloadRow(
    download: Download,
    progress: Option<ProgressEvent>,
    selected: Signal<Option<i64>>,
    actions: RowActions,
    flip_menu: bool,
) -> Element {
    let id = download.id;
    let status = download.status;
    let is_selected = selected() == Some(id);
    let mut menu_open = use_signal(|| false);
    // Live numbers win while the job runs; the stored ones are saved only every few seconds.
    let (downloaded, total) =
        progress
            .as_ref()
            .map_or((download.downloaded_bytes, download.total_bytes), |event| {
                (
                    event.downloaded_bytes,
                    event.total_bytes.or(download.total_bytes),
                )
            });
    let percent = progress_percent(downloaded, total);
    let fill_width = percent.unwrap_or(0);
    let stats = row_stats(
        status,
        progress
            .as_ref()
            .map(|event| (event.speed_bytes_per_sec, event.eta_secs)),
        percent,
    );
    let status_line = status_line(
        &download,
        progress
            .as_ref()
            .map(|e| e.segments.len())
            // Video jobs have no segments, so there is no part count to show.
            .filter(|&count| count > 0),
        progress.as_ref().and_then(|e| e.peers),
    );
    let kind = FileKind::of(&download);
    let row_class = match (is_selected, menu_open()) {
        (_, true) => "row selected menu-active",
        (true, false) => "row selected",
        (false, false) => "row",
    };
    let menu_class = match (menu_open(), flip_menu) {
        (true, true) => "menu open menu-up",
        (true, false) => "menu open",
        (false, true) => "menu menu-up",
        (false, false) => "menu",
    };
    // Menu items close the menu, then run their action.
    let from_menu = move |handler: EventHandler<i64>| {
        move |_| {
            menu_open.set(false);
            handler.call(id);
        }
    };

    rsx! {
        li {
            class: row_class,
            aria_current: if is_selected { "true" },
            tabindex: "0",
            onclick: move |event| {
                // Keep the click off the list area, which would clear the selection.
                event.stop_propagation();
                toggle(selected, id);
            },
            onkeydown: move |event| {
                if matches!(event.key(), Key::Enter) || event.key() == Key::Character(" ".into()) {
                    toggle(selected, id);
                } else if matches!(event.key(), Key::Escape) {
                    selected.set(None);
                }
            },
            span { class: "tile", aria_hidden: "true",
                Icon { path: kind.icon(), size: 20 }
            }
            div { class: "row-body",
                div { class: "row-name", title: "{download.file_name}", "{download.file_name}" }
                div { class: "row-meta",
                    span { class: "meta-size", "{size_text(status, downloaded, total)}" }
                    span { class: "meta-status {status_text_class(&download)}", title: "{status_line}", "{status_line}" }
                    if status == Status::Completed {
                        if let Some(took) = took_text(download.active_secs) {
                            span { class: "meta-took", "{took}" }
                        }
                        if let Some(average) = average_text(total.unwrap_or(downloaded), download.active_secs) {
                            span { class: "meta-took meta-avg", "{average}" }
                        }
                    }
                    span { class: "meta-engine", "{engine_label(download.engine)}" }
                    if download.priority != Priority::Normal {
                        span { class: "meta-priority", "{priority_label(download.priority)} priority" }
                    }
                }
                if shows_bar(status) {
                    div {
                        class: "bar",
                        role: "progressbar",
                        aria_label: "Progress",
                        aria_valuemin: "0",
                        aria_valuemax: "100",
                        aria_valuenow: "{fill_width}",
                        div {
                            class: "bar-fill {status_class(status)}",
                            style: "width: {fill_width}%",
                        }
                    }
                }
            }
            div { class: "row-stats",
                span { class: "stat-main",
                    if let Some(percent) = stats.percent {
                        span { class: "stat-percent", "{percent}%" }
                    }
                    if !stats.speed.is_empty() {
                        span { class: "stat-speed", "{stats.speed}" }
                    }
                }
                span { class: "stat-sub", "{stats.eta}" }
            }
            div {
                class: "row-actions",
                // The buttons here handle their own clicks and keys. The row must not toggle too.
                onclick: move |event| event.stop_propagation(),
                onkeydown: move |event| {
                    event.stop_propagation();
                    if event.key() == Key::Escape {
                        if menu_open() {
                            menu_open.set(false);
                        } else {
                            selected.set(None);
                        }
                    }
                },
                if can_pause(status) {
                    IconButton {
                        icon: PAUSE,
                        label: "Pause",
                        onclick: move |()| actions.pause.call(id),
                    }
                } else if status == Status::Paused {
                    IconButton {
                        icon: RESUME,
                        label: "Resume",
                        onclick: move |()| actions.resume.call(id),
                    }
                } else if status == Status::Failed {
                    IconButton {
                        icon: RETRY,
                        label: "Retry",
                        onclick: move |()| actions.resume.call(id),
                    }
                }
                IconButton {
                    icon: FOLDER,
                    label: "Show in folder",
                    onclick: move |()| actions.show_folder.call(id),
                }
                div { class: "more",
                    button {
                        class: "icon-btn",
                        r#type: "button",
                        title: "More actions",
                        aria_label: "More actions for {download.file_name}",
                        aria_haspopup: "menu",
                        aria_expanded: "{menu_open()}",
                        onclick: move |_| menu_open.toggle(),
                        Icon { path: MORE, size: 16 }
                    }
                    if menu_open() {
                        // Clicks outside the menu land here and close it.
                        div { class: "menu-backdrop", onclick: move |_| menu_open.set(false) }
                    }
                    div { class: menu_class, role: "menu",
                        MenuItem {
                            icon: STOP,
                            label: "Stop",
                            disabled: !can_pause(status),
                            onclick: from_menu(actions.pause),
                        }
                        MenuItem {
                            icon: RETRY,
                            label: "Retry",
                            disabled: status != Status::Failed,
                            onclick: from_menu(actions.resume),
                        }
                        if can_refresh_link(&download) {
                            MenuItem {
                                icon: LINK,
                                label: "Refresh link",
                                disabled: false,
                                onclick: from_menu(actions.refresh_link),
                            }
                        }
                        MenuItem {
                            icon: COPY,
                            label: "Copy SHA-256",
                            disabled: !can_copy_sha256(&download),
                            onclick: from_menu(actions.copy_sha256),
                        }
                        div { class: "menu-sep", role: "separator" }
                        p { class: "menu-heading", "Priority" }
                        for (value, label) in PRIORITIES {
                            button {
                                class: "menu-item",
                                r#type: "button",
                                role: "menuitemradio",
                                aria_checked: "{download.priority == value}",
                                onclick: move |_| {
                                    menu_open.set(false);
                                    actions.priority.call((id, value));
                                },
                                span { class: "menu-check",
                                    if download.priority == value {
                                        Icon { path: CHECK, size: 14 }
                                    }
                                }
                                span { "{label}" }
                            }
                        }
                        div { class: "menu-sep", role: "separator" }
                        MenuItem {
                            icon: DELETE,
                            label: "Delete",
                            danger: true,
                            disabled: false,
                            onclick: from_menu(actions.delete),
                        }
                    }
                }
            }
        }
    }
}

/// Renders one item of the row menu.
#[component]
fn MenuItem(
    icon: &'static str,
    label: &'static str,
    disabled: bool,
    #[props(default)] danger: bool,
    onclick: EventHandler<()>,
) -> Element {
    rsx! {
        button {
            class: if danger { "menu-item menu-danger" } else { "menu-item" },
            r#type: "button",
            role: "menuitem",
            disabled,
            onclick: move |_| onclick.call(()),
            Icon { path: icon, size: 16 }
            span { "{label}" }
        }
    }
}

/// A second click on the selected row unselects it.
fn toggle(mut selected: Signal<Option<i64>>, id: i64) {
    let next = if selected() == Some(id) {
        None
    } else {
        Some(id)
    };
    selected.set(next);
}
