//! The dimmed backdrop that holds a modal dialog.

use dioxus::prelude::*;

/// Renders the backdrop around a dialog. The Escape key closes the dialog.
#[component]
pub fn Overlay(on_close: EventHandler<()>, children: Element) -> Element {
    rsx! {
        div {
            class: "overlay",
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    on_close.call(());
                }
            },
            {children}
        }
    }
}
