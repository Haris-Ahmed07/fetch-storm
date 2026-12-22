//! "Add to Chrome" helper: steps to load the browser extension by hand.

use std::process::Command;

use dioxus::prelude::*;

use super::components::icon::{self, Icon};
use super::components::overlay::Overlay;

const EXTENSIONS_URL: &str = "chrome://extensions";
// Tried in order. Each launcher with its profile folder under the user config
// dir. A failed launch is not an error: the user gets the text to type instead.
const CHROME_LAUNCHERS: [(&str, &str); 4] = [
    ("google-chrome", "google-chrome"),
    ("chromium", "chromium"),
    ("brave-browser", "BraveSoftware/Brave-Browser"),
    ("microsoft-edge", "microsoft-edge"),
];
const OPEN_HINT: &str = "Chrome is open and the link is copied.";
const LOCAL_STATE: &str = "Local State";
const PROFILE_NAME_MAX: usize = 64;
const FIREFOX_LAUNCHER: &str = "firefox";
const FIREFOX_DEBUG_URL: &str = "about:debugging#/runtime/this-firefox";
const FIREFOX_FOLDER: &str = "firefox";
const FIREFOX_MANIFEST: &str = "manifest.json";
const FIREFOX_OPEN_HINT: &str = "Firefox is open and the link is copied.";

/// Opens the target with the first launcher that starts.
fn launch_first(launchers: &[&str], target: &str) -> bool {
    launchers
        .iter()
        .any(|launcher| Command::new(launcher).arg(target).spawn().is_ok())
}

/// Opens the link in the browser's last used profile. Without a profile, a
/// browser with several profiles shows its profile picker instead of the page.
fn launch_chrome(target: &str) -> bool {
    CHROME_LAUNCHERS.iter().any(|(launcher, folder)| {
        let mut command = Command::new(launcher);
        if let Some(profile) = last_used_profile(folder) {
            command.arg(format!("--profile-directory={profile}"));
        }
        command.arg(target).spawn().is_ok()
    })
}

/// Firefox blocks `about:` links that other apps send, so it opens with no
/// page. The link goes to the clipboard, ready to paste.
fn launch_firefox() -> bool {
    Command::new(FIREFOX_LAUNCHER).spawn().is_ok()
}

/// The manifest to pick in Firefox, inside the extension folder.
fn firefox_manifest_path(folder: &str) -> String {
    std::path::Path::new(folder)
        .join(FIREFOX_FOLDER)
        .join(FIREFOX_MANIFEST)
        .display()
        .to_string()
}

/// The profile folder the browser used last, read from its local state file.
fn last_used_profile(folder: &str) -> Option<String> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::Path::new(&home).join(".config"))
        })?;
    let text = std::fs::read_to_string(config.join(folder).join(LOCAL_STATE)).ok()?;
    profile_from_local_state(&text)
}

/// The last used profile name in a browser local state file, if it is safe to use.
fn profile_from_local_state(text: &str) -> Option<String> {
    let state: serde_json::Value = serde_json::from_str(text).ok()?;
    let name = state.pointer("/profile/last_used")?.as_str()?;
    is_safe_profile_name(name).then(|| name.to_owned())
}

/// The name comes from a file on disk and goes on a command line, so only
/// plain folder names like "Default" or "Profile 1" are accepted.
fn is_safe_profile_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= PROFILE_NAME_MAX
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == ' ' || ch == '_' || ch == '-')
        && !name.starts_with('-')
}

/// Quotes text as a JavaScript string literal.
fn js_string(text: &str) -> String {
    // Escape so a path with quotes or backslashes cannot break out of the literal.
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for ch in text.chars() {
        match ch {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            _ => literal.push(ch),
        }
    }
    literal.push('"');
    literal
}

/// Renders the dialog that helps the user install the browser extension.
#[component]
pub fn ExtensionHelper(
    folder_path: String,
    xpi_path: String,
    /// How many browsers are paired with this app.
    paired: usize,
    on_forget: EventHandler<()>,
    on_close: EventHandler<()>,
) -> Element {
    let mut notice = use_signal(String::new);
    let mut show_manual = use_signal(|| false);

    let copy_path = {
        let folder_path = folder_path.clone();
        move |_| {
            document::eval(&format!(
                "navigator.clipboard.writeText({})",
                js_string(&folder_path)
            ));
            notice.set("Folder path copied.".to_owned());
        }
    };
    // Chrome refuses chrome:// links that other apps send, so it opens on a
    // blank tab. The link goes to the clipboard, ready to paste.
    let open_extensions = move |_| {
        let copied = crate::clipboard::copy_text(EXTENSIONS_URL).is_ok();
        if launch_chrome(EXTENSIONS_URL) && copied {
            notice.set(OPEN_HINT.to_owned());
            show_manual.set(false);
        } else {
            notice.set(String::new());
            show_manual.set(true);
        }
    };
    let manifest_path = firefox_manifest_path(&folder_path);
    let copy_manifest = {
        let manifest_path = manifest_path.clone();
        move |_| {
            document::eval(&format!(
                "navigator.clipboard.writeText({})",
                js_string(&manifest_path)
            ));
            notice.set("Manifest path copied.".to_owned());
        }
    };
    let open_firefox_debug = move |_| {
        let copied = crate::clipboard::copy_text(FIREFOX_DEBUG_URL).is_ok();
        if launch_firefox() && copied {
            notice.set(FIREFOX_OPEN_HINT.to_owned());
        } else {
            notice.set(format!(
                "Open Firefox and type this in the address bar: {FIREFOX_DEBUG_URL}"
            ));
        }
    };
    let install_xpi = {
        let xpi_path = xpi_path.clone();
        move |_| {
            if launch_first(&[FIREFOX_LAUNCHER], &xpi_path) {
                notice.set("Firefox opened the .xpi file.".to_owned());
            } else {
                notice.set(format!("Open Firefox and drop this file on it: {xpi_path}"));
            }
        }
    };

    rsx! {
        Overlay {
            on_close,
            section {
                class: "ext-helper dialog",
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "ext-title",
                h2 { id: "ext-title", class: "dialog-title", "Add FetchStorm to your browser" }
                p { class: "ext-note", "Chrome, Edge and Brave. No store needed." }
                ol { class: "ext-steps",
                    Step { number: 1, icon: icon::COPY, title: "Copy the folder path",
                        div { class: "ext-path-row",
                            code { class: "ext-path", title: "{folder_path}", "{folder_path}" }
                            button { class: "btn", r#type: "button", onclick: copy_path, "Copy" }
                        }
                    }
                    Step { number: 2, icon: icon::GLOBE, title: "Open Chrome extensions",
                        div { class: "ext-line",
                            button { class: "btn", r#type: "button", onclick: open_extensions,
                                "Open Chrome"
                            }
                            p { class: "ext-hint",
                                "Then press "
                                kbd { "Ctrl+L" }
                                ", "
                                kbd { "Ctrl+V" }
                                ", "
                                kbd { "Enter" }
                            }
                        }
                        if show_manual() {
                            p { class: "ext-manual",
                                "Open Chrome and type this in the address bar: "
                                code { "{EXTENSIONS_URL}" }
                            }
                        }
                    }
                    Step { number: 3, icon: icon::BOX, title: "Load the extension",
                        p { class: "ext-hint",
                            "Turn on Developer mode. Click Load unpacked. Pick the folder from step 1."
                        }
                    }
                }
                if !notice().is_empty() {
                    p { class: "ext-notice", role: "status", "{notice}" }
                }
                section { class: "ext-firefox",
                    h3 { class: "ext-heading", "Load in Firefox (until restart)" }
                    ol { class: "ext-steps",
                        Step { number: 1, icon: icon::GLOBE, title: "Open Firefox debugging",
                            div { class: "ext-line",
                                button {
                                    class: "btn",
                                    r#type: "button",
                                    onclick: open_firefox_debug,
                                    "Open Firefox"
                                }
                                p { class: "ext-hint",
                                    "Then press "
                                    kbd { "Ctrl+L" }
                                    ", "
                                    kbd { "Ctrl+V" }
                                    ", "
                                    kbd { "Enter" }
                                }
                            }
                        }
                        Step { number: 2, icon: icon::BOX, title: "Load Temporary Add-on",
                            p { class: "ext-hint", "Click Load Temporary Add-on." }
                        }
                        Step { number: 3, icon: icon::COPY, title: "Pick manifest.json",
                            div { class: "ext-path-row",
                                code { class: "ext-path", title: "{manifest_path}", "{manifest_path}" }
                                button {
                                    class: "btn",
                                    r#type: "button",
                                    onclick: copy_manifest,
                                    "Copy"
                                }
                            }
                        }
                    }
                    p { class: "ext-hint",
                        "Firefox removes temporary add-ons when it restarts. A signed version will install for good."
                    }
                    div { class: "ext-install",
                        div { class: "setting-text",
                            p { class: "ext-install-title", "Install in Firefox" }
                            p { class: "ext-hint", "Works only after the add-on is signed." }
                        }
                        button { class: "btn", r#type: "button", onclick: install_xpi, "Install .xpi" }
                    }
                }
                div { class: "ext-install",
                    div { class: "setting-text",
                        p { class: "ext-install-title", "Paired browsers: {paired}" }
                        p { class: "ext-hint", "Only paired browsers can send downloads here." }
                    }
                    button {
                        class: "btn",
                        r#type: "button",
                        disabled: paired == 0,
                        onclick: move |_| on_forget.call(()),
                        "Forget all"
                    }
                }
                div { class: "dialog-actions",
                    button {
                        class: "btn btn-primary",
                        r#type: "button",
                        onclick: move |_| on_close.call(()),
                        "Done"
                    }
                }
            }
        }
    }
}

/// One numbered step. The line between steps is drawn by the style sheet.
#[component]
fn Step(number: u8, icon: &'static str, title: &'static str, children: Element) -> Element {
    rsx! {
        li { class: "ext-step",
            span { class: "ext-marker", "{number}" }
            div { class: "ext-step-body",
                h3 { class: "ext-step-title",
                    Icon { path: icon, size: 16 }
                    span { "{title}" }
                }
                {children}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{firefox_manifest_path, profile_from_local_state};

    #[test]
    fn the_firefox_manifest_sits_in_the_firefox_folder() {
        // Built with join so the expected separator matches the platform.
        let expected = std::path::Path::new("/opt/fetchstorm/extension")
            .join("firefox")
            .join("manifest.json");
        assert_eq!(
            firefox_manifest_path("/opt/fetchstorm/extension"),
            expected.display().to_string()
        );
    }

    #[test]
    fn the_last_used_profile_is_read_from_local_state() {
        let state = r#"{"profile":{"last_used":"Profile 1"}}"#;
        assert_eq!(
            profile_from_local_state(state).as_deref(),
            Some("Profile 1")
        );
    }

    #[test]
    fn a_missing_or_unsafe_profile_name_is_ignored() {
        assert_eq!(profile_from_local_state("{}"), None);
        assert_eq!(profile_from_local_state("not json"), None);
        let flag = r#"{"profile":{"last_used":"--evil"}}"#;
        assert_eq!(profile_from_local_state(flag), None);
        let path = r#"{"profile":{"last_used":"../x"}}"#;
        assert_eq!(profile_from_local_state(path), None);
    }
}
