//! The about dialog: version, links and credits.

use dioxus::prelude::*;

use super::components::icon::{self, Icon};
use super::components::overlay::Overlay;

const APP_NAME: &str = "FetchStorm";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const TAGLINE: &str = "A free, open-source download manager.";
const LICENSE_TEXT: &str = "MIT, free and open source";
const DEVELOPER_NAME: &str = "Haris Ahmed";
const DEVELOPER_EMAIL: &str = "haris.14787@gmail.com";
const DEVELOPER_EMAIL_LINK: &str = "mailto:haris.14787@gmail.com";
const DEVELOPER_GITHUB_TEXT: &str = "github.com/Haris-Ahmed07";
const DEVELOPER_GITHUB_LINK: &str = "https://github.com/Haris-Ahmed07";
const FFMPEG_BUILD_TEXT: &str = "BtbN/FFmpeg-Builds";
const FFMPEG_BUILD_LINK: &str = "https://github.com/BtbN/FFmpeg-Builds";

const OPEN_FAILED: &str = "Cannot open the link. Copy it and open it by hand.";

/// Opens a link in the system browser or mail app, not in this window.
fn open_outside(link: &str) -> Result<(), String> {
    open::that_detached(link).map_err(|error| format!("{OPEN_FAILED} ({error})"))
}

/// About window.
#[component]
pub fn AboutDialog(on_close: EventHandler<()>) -> Element {
    let mut link_error = use_signal(|| None::<String>);
    // A plain `href` would load the page inside the app window.
    let open_link =
        use_callback(move |link: &'static str| link_error.set(open_outside(link).err()));

    rsx! {
        Overlay {
            on_close,
            div {
                class: "dialog about",
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "about-title",
                div { class: "about-hero",
                    span { class: "about-mark",
                        Icon { path: icon::BOLT, size: 28 }
                    }
                    h2 { id: "about-title", class: "about-name", "{APP_NAME}" }
                    p { class: "about-version", "{APP_VERSION}" }
                    p { class: "about-tagline", "{TAGLINE}" }
                }
                ul { class: "about-rows",
                    AboutRow { icon: icon::USER, label: "Developer", value: DEVELOPER_NAME }
                    AboutRow {
                        icon: icon::MAIL,
                        label: "Email",
                        value: DEVELOPER_EMAIL,
                        link: DEVELOPER_EMAIL_LINK,
                        on_open: open_link,
                    }
                    AboutRow {
                        icon: icon::GITHUB,
                        label: "GitHub",
                        value: DEVELOPER_GITHUB_TEXT,
                        link: DEVELOPER_GITHUB_LINK,
                        on_open: open_link,
                    }
                    AboutRow { icon: icon::SCALE, label: "License", value: LICENSE_TEXT }
                }
                h3 { class: "about-section", "Built with" }
                ul { class: "about-credits",
                    li { "yt-dlp (Unlicense)" }
                    li {
                        "FFmpeg (LGPL 2.1+), build source "
                        a {
                            class: "about-link",
                            href: FFMPEG_BUILD_LINK,
                            onclick: move |event| {
                                event.prevent_default();
                                open_link.call(FFMPEG_BUILD_LINK);
                            },
                            "{FFMPEG_BUILD_TEXT}"
                        }
                    }
                    li { "Dioxus" }
                    li { "librqbit (Apache-2.0)" }
                }
                if let Some(message) = link_error() {
                    p { class: "dialog-error", role: "alert", "{message}" }
                }
                div { class: "dialog-actions",
                    button {
                        class: "btn btn-primary",
                        r#type: "button",
                        onclick: move |_| on_close.call(()),
                        "Close"
                    }
                }
            }
        }
    }
}

/// One line of facts: an icon tile, a label and a value. A link row opens outside the app.
#[component]
fn AboutRow(
    icon: &'static str,
    label: &'static str,
    value: &'static str,
    link: Option<&'static str>,
    on_open: Option<EventHandler<&'static str>>,
) -> Element {
    let body = rsx! {
        span { class: "about-tile",
            Icon { path: icon, size: 16 }
        }
        span { class: "about-label", "{label}" }
        span { class: "about-value", "{value}" }
    };
    rsx! {
        li {
            if let (Some(link), Some(on_open)) = (link, on_open) {
                a {
                    class: "about-row about-row-link",
                    href: link,
                    onclick: move |event| {
                        event.prevent_default();
                        on_open.call(link);
                    },
                    {body}
                    span { class: "about-go",
                        Icon { path: icon::EXTERNAL, size: 14 }
                    }
                }
            } else {
                div { class: "about-row", {body} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_three_numbers() {
        let parts: Vec<&str> = APP_VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "{APP_VERSION}");
        assert!(
            parts.iter().all(|part| part.parse::<u32>().is_ok()),
            "{APP_VERSION}"
        );
    }

    #[test]
    fn the_links_point_at_the_developer() {
        assert!(DEVELOPER_EMAIL_LINK.starts_with("mailto:"));
        assert!(DEVELOPER_EMAIL_LINK.ends_with(DEVELOPER_EMAIL));
        assert!(DEVELOPER_GITHUB_LINK
            .ends_with(DEVELOPER_GITHUB_TEXT.trim_start_matches("github.com/")));
        assert!(DEVELOPER_GITHUB_LINK.starts_with("https://"));
    }
}
