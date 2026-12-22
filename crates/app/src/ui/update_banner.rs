//! The banner that tells the user about a newer release.

use dioxus::prelude::*;

/// Renders the banner that offers a newer release.
#[component]
pub fn UpdateBanner(
    version: String,
    on_download: EventHandler<()>,
    on_later: EventHandler<()>,
) -> Element {
    rsx! {
        div { class: "banner banner-update", role: "status",
            span { "FetchStorm {version} is available" }
            span { class: "spacer" }
            button {
                class: "btn btn-primary",
                r#type: "button",
                onclick: move |_| on_download.call(()),
                "Download"
            }
            button {
                class: "btn",
                r#type: "button",
                onclick: move |_| on_later.call(()),
                "Later"
            }
        }
    }
}
