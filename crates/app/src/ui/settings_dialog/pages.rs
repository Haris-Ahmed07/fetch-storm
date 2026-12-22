//! The pages of the settings dialog, one component each.

use dioxus::prelude::*;
use fetchstorm_core::model::{CookieBrowser, Theme};
use fetchstorm_core::store::{MAX_MAX_PARALLEL, MIN_MAX_PARALLEL, MIN_REMOTE_PORT};

use super::constants::{
    BROWSER_HELP, BROWSER_NONE_LABEL, NO_FOLDER_TEXT, REMOTE_NOTE, REMOTE_PENDING, UNIT_MB,
};
use super::draft::Draft;
use super::types::SpeedUnit;
use crate::folder_picker::pick_folder;
use crate::services::RemoteInfo;
use crate::ui::components::controls::{Card, Segmented, SettingRow, ToggleRow};
use crate::ui::components::icon::{self, Icon};
use crate::ui::remote_panel::RemotePanel;

/// Renders the folder, appearance and app settings.
#[component]
pub(super) fn GeneralPage(draft: Signal<Draft>, busy: bool) -> Element {
    let folder_text = draft().dir.map_or_else(
        || NO_FOLDER_TEXT.to_owned(),
        |dir| dir.display().to_string(),
    );
    let theme_options = Theme::ALL
        .map(|theme| (theme.as_str(), theme.label()))
        .to_vec();
    rsx! {
        Card { title: "Download folder", help: "Where new downloads are saved.",
            div { class: "folder-field",
                span { class: "folder-icon", Icon { path: icon::FOLDER, size: 16 } }
                p { class: "folder-path", title: "{folder_text}", "{folder_text}" }
                button {
                    class: "btn",
                    r#type: "button",
                    disabled: busy,
                    onclick: move |_| {
                        spawn(async move {
                            let start = draft.peek().dir.clone();
                            if let Some(dir) = pick_folder(start.as_deref()).await {
                                draft.write().dir = Some(dir);
                            }
                        });
                    },
                    "Browse"
                }
            }
            ToggleRow {
                id: "sort",
                title: "Sort into folders",
                help: "Save each download in a folder named after its type.",
                checked: draft().sort_downloads,
                disabled: busy,
                on_toggle: move |on| draft.write().sort_downloads = on,
            }
        }
        Card { title: "Appearance",
            SettingRow { id: "theme", title: "Theme", help: None,
                Segmented {
                    name: "theme",
                    label: "Theme",
                    options: theme_options,
                    selected: draft().theme.as_str().to_owned(),
                    disabled: busy,
                    // Only the three fixed names parse, so any other text keeps the theme.
                    on_change: move |value: String| {
                        if let Some(theme) = Theme::parse(&value) {
                            draft.write().theme = theme;
                        }
                    },
                }
            }
        }
        Card { title: "App",
            ToggleRow {
                id: "tray",
                title: "Close to tray",
                help: "Keep downloading when the window closes.",
                checked: draft().close_to_tray,
                disabled: busy,
                on_toggle: move |on| draft.write().close_to_tray = on,
            }
            ToggleRow {
                id: "notify",
                title: "Notifications",
                help: "Tell me when a download ends.",
                checked: draft().notifications,
                disabled: busy,
                on_toggle: move |on| draft.write().notifications = on,
            }
            ToggleRow {
                id: "updates",
                title: "Check for updates",
                help: "Look for a new version when the app starts.",
                checked: draft().update_check,
                disabled: busy,
                on_toggle: move |on| draft.write().update_check = on,
            }
        }
    }
}

/// Renders the queue and speed limit settings.
#[component]
pub(super) fn DownloadsPage(draft: Signal<Draft>, busy: bool) -> Element {
    let unit_options = [SpeedUnit::Kb, SpeedUnit::Mb]
        .map(|unit| (unit.label(), unit.label()))
        .to_vec();
    rsx! {
        Card { title: "Queue",
            SettingRow { id: "parallel", title: "Run at once", help: "Downloads that run together.",
                input {
                    class: "input input-num",
                    r#type: "number",
                    "aria-labelledby": "parallel-label",
                    min: "{MIN_MAX_PARALLEL}",
                    max: "{MAX_MAX_PARALLEL}",
                    value: "{draft().limit_text}",
                    disabled: busy,
                    oninput: move |event| draft.write().limit_text = event.value(),
                }
            }
            ToggleRow {
                id: "stop-sharing",
                title: "Stop sharing when done",
                help: "Stop seeding a torrent once it has finished.",
                checked: draft().stop_sharing,
                disabled: busy,
                on_toggle: move |on| draft.write().stop_sharing = on,
            }
        }
        Card { title: "Speed limit", help: "For all downloads together. 0 means no limit.",
            SettingRow { id: "speed", title: "Limit", help: None,
                div { class: "speed-control",
                    input {
                        class: "input input-num",
                        r#type: "number",
                        "aria-labelledby": "speed-label",
                        min: "0",
                        value: "{draft().speed_text}",
                        disabled: busy,
                        oninput: move |event| draft.write().speed_text = event.value(),
                    }
                    Segmented {
                        name: "speed-unit",
                        label: "Speed limit unit",
                        options: unit_options,
                        selected: draft().speed_unit.label().to_owned(),
                        disabled: busy,
                        on_change: move |value: String| {
                            draft.write().speed_unit =
                                if value == UNIT_MB { SpeedUnit::Mb } else { SpeedUnit::Kb };
                        },
                    }
                }
            }
        }
    }
}

/// Renders the browser login setting for videos.
#[component]
pub(super) fn VideoPage(draft: Signal<Draft>, busy: bool) -> Element {
    let browser = draft().video_browser;
    rsx! {
        Card { title: "Browser login", help: "Use a browser you are signed in to.",
            SettingRow { id: "video-browser", title: "Login from", help: None,
                select {
                    class: "select",
                    "aria-labelledby": "video-browser-label",
                    "aria-describedby": "video-browser-note",
                    disabled: busy,
                    // Only names of the fixed list parse, so any other text means no browser.
                    onchange: move |event| {
                        draft.write().video_browser = CookieBrowser::parse(&event.value());
                    },
                    option { value: "", selected: browser.is_none(), "{BROWSER_NONE_LABEL}" }
                    for choice in CookieBrowser::ALL {
                        option {
                            value: choice.as_str(),
                            selected: browser == Some(choice),
                            "{choice.label()}"
                        }
                    }
                }
            }
            p { id: "video-browser-note", class: "card-note", "{BROWSER_HELP}" }
        }
    }
}

/// Renders the clipboard watch setting.
#[component]
pub(super) fn BrowserPage(draft: Signal<Draft>, busy: bool) -> Element {
    rsx! {
        Card { title: "Clipboard",
            ToggleRow {
                id: "clipboard",
                title: "Watch for links",
                help: "Offer to add a link when you copy one.",
                checked: draft().clipboard_watch,
                disabled: busy,
                on_toggle: move |on| draft.write().clipboard_watch = on,
            }
        }
    }
}

/// Renders the phone remote settings and, while it runs, its connection details.
#[component]
pub(super) fn PhonePage(
    draft: Signal<Draft>,
    busy: bool,
    /// Present while the saved remote runs.
    running: Option<RemoteInfo>,
    /// Why the remote did not start. Shown in place of the waiting note.
    error: Option<String>,
    on_new_pin: EventHandler<()>,
) -> Element {
    rsx! {
        Card { title: "Phone remote", help: "Watch and steer downloads from a phone on your Wi-Fi.",
            ToggleRow {
                id: "remote",
                title: "Turn on",
                help: "Nothing listens while it is off.",
                checked: draft().remote_enabled,
                disabled: busy,
                on_toggle: move |on| draft.write().remote_enabled = on,
            }
            if draft().remote_enabled {
                SettingRow { id: "remote-port", title: "Port", help: None,
                    input {
                        class: "input input-num",
                        r#type: "number",
                        "aria-labelledby": "remote-port-label",
                        min: "{MIN_REMOTE_PORT}",
                        max: "65535",
                        value: "{draft().remote_port_text}",
                        disabled: busy,
                        oninput: move |event| draft.write().remote_port_text = event.value(),
                    }
                }
            }
            p { class: "card-note", "{REMOTE_NOTE}" }
        }
        if draft().remote_enabled {
            if let Some(info) = running {
                RemotePanel { info, on_new_pin, busy }
            } else if let Some(message) = error {
                p { class: "card-note card-error", role: "alert", "{message}" }
            } else {
                p { class: "card-note", "{REMOTE_PENDING}" }
            }
        }
    }
}
