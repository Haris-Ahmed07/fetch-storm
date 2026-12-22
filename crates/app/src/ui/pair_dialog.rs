//! "A browser extension wants to send downloads": asks before a browser is paired.

use dioxus::prelude::*;

use super::components::overlay::Overlay;

/// Renders the dialog that asks the user to allow or deny a browser pairing.
#[component]
pub fn PairDialog(on_allow: EventHandler<()>, on_deny: EventHandler<()>) -> Element {
    rsx! {
        // Escape denies, so a stray key never pairs a browser.
        Overlay { on_close: on_deny,
            form {
                class: "dialog dialog-confirm",
                role: "alertdialog",
                "aria-modal": "true",
                "aria-labelledby": "pair-title",
                "aria-describedby": "pair-text",
                onsubmit: move |event| {
                    event.prevent_default();
                    on_allow.call(());
                },
                h2 { id: "pair-title", class: "dialog-title", "Allow a browser?" }
                p { id: "pair-text", class: "dialog-hint",
                    "A browser extension wants to send downloads to FetchStorm. Allow?"
                }
                div { class: "dialog-actions",
                    // Focus starts on Deny, so a stray Enter does not pair a browser.
                    button {
                        class: "btn",
                        r#type: "button",
                        autofocus: true,
                        onclick: move |_| on_deny.call(()),
                        "Deny"
                    }
                    button { class: "btn btn-primary", r#type: "submit", "Allow" }
                }
            }
        }
    }
}
