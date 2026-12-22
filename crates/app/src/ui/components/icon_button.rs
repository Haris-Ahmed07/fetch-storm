//! A square button that shows only an icon.

use dioxus::prelude::*;

use super::icon::Icon;

/// Renders an icon button. The label is the tooltip and the accessible name.
#[component]
pub fn IconButton(icon: &'static str, label: &'static str, onclick: EventHandler<()>) -> Element {
    rsx! {
        button {
            class: "icon-btn",
            r#type: "button",
            title: label,
            aria_label: label,
            onclick: move |_| onclick.call(()),
            Icon { path: icon, size: 16 }
        }
    }
}
