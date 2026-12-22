//! The settings dialog shell: navigation, footer and save handling.

use std::path::PathBuf;

use dioxus::prelude::*;
use fetchstorm_core::model::{CookieBrowser, Theme};

use super::draft::{split_speed_limit, Draft};
use super::pages::{BrowserPage, DownloadsPage, GeneralPage, PhonePage, VideoPage};
use super::types::{Section, SettingsValues};
use crate::services::RemoteInfo;
use crate::ui::components::icon::Icon;
use crate::ui::components::overlay::Overlay;

/// Renders the settings dialog. Edits stay in a draft until the user saves.
#[component]
pub fn SettingsDialog(
    current: Option<PathBuf>,
    current_limit: usize,
    current_speed_limit: Option<u64>,
    current_stop_sharing: bool,
    current_clipboard_watch: bool,
    current_close_to_tray: bool,
    current_notifications: bool,
    current_update_check: bool,
    current_video_browser: Option<CookieBrowser>,
    current_sort_downloads: bool,
    current_theme: Theme,
    current_remote_enabled: bool,
    current_remote_port: u16,
    /// Present while the phone remote runs.
    remote_info: Option<RemoteInfo>,
    /// Why the phone remote does not run, if it failed to start.
    remote_error: Option<String>,
    on_new_pin: EventHandler<()>,
    /// Error from the last save attempt.
    error: Option<String>,
    busy: bool,
    on_save: EventHandler<SettingsValues>,
    on_close: EventHandler<()>,
    /// The page shown first.
    #[props(default)]
    start_section: Section,
) -> Element {
    let (speed_text, speed_unit) = split_speed_limit(current_speed_limit);
    let initial = use_hook(|| Draft {
        dir: current.clone(),
        limit_text: current_limit.to_string(),
        speed_text,
        speed_unit,
        stop_sharing: current_stop_sharing,
        clipboard_watch: current_clipboard_watch,
        close_to_tray: current_close_to_tray,
        notifications: current_notifications,
        update_check: current_update_check,
        video_browser: current_video_browser,
        sort_downloads: current_sort_downloads,
        theme: current_theme,
        remote_enabled: current_remote_enabled,
        remote_port_text: current_remote_port.to_string(),
    });
    let draft = use_signal(|| initial.clone());
    let mut section = use_signal(|| start_section);
    let mut input_error = use_signal(|| None::<String>);
    let shown_error = input_error().or(error);
    let dirty = draft() != initial;
    let can_save = !busy && draft().dir.is_some();

    rsx! {
        Overlay {
            on_close,
            div {
                class: "dialog settings",
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "settings-title",
                h2 { id: "settings-title", class: "settings-title", "Settings" }
                div { class: "settings-body",
                    nav { class: "settings-nav", "aria-label": "Settings sections",
                        for item in Section::ALL {
                            button {
                                class: "settings-tab",
                                key: "{item.label()}",
                                r#type: "button",
                                "aria-current": (section() == item).then_some("page"),
                                onclick: move |_| section.set(item),
                                Icon { path: item.icon(), size: 16 }
                                span { "{item.label()}" }
                            }
                        }
                    }
                    div { class: "settings-content",
                        match section() {
                            Section::General => rsx! { GeneralPage { draft, busy } },
                            Section::Downloads => rsx! { DownloadsPage { draft, busy } },
                            Section::Video => rsx! { VideoPage { draft, busy } },
                            Section::Browser => rsx! { BrowserPage { draft, busy } },
                            Section::Phone => rsx! {
                                PhonePage {
                                    draft,
                                    busy,
                                    running: remote_info.clone().filter(|_| current_remote_enabled),
                                    error: remote_error.clone(),
                                    on_new_pin,
                                }
                            },
                        }
                    }
                }
                div { class: "settings-foot",
                    if let Some(message) = shown_error {
                        p { class: "settings-status settings-error", role: "alert", "{message}" }
                    } else if dirty {
                        p { class: "settings-status", role: "status", "Unsaved changes" }
                    }
                    div { class: "settings-actions",
                        button {
                            class: "btn",
                            r#type: "button",
                            onclick: move |_| on_close.call(()),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-primary",
                            r#type: "button",
                            disabled: !can_save,
                            onclick: move |_| match draft().to_values() {
                                Ok(values) => {
                                    input_error.set(None);
                                    on_save.call(values);
                                }
                                Err(message) => input_error.set(Some(message)),
                            },
                            "Save"
                        }
                    }
                }
            }
        }
    }
}
