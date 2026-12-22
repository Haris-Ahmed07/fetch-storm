//! "Quit FetchStorm?": asks before the app quits while downloads run.

use dioxus::prelude::*;

use super::components::overlay::Overlay;

/// The question for `running` active downloads.
pub(crate) fn quit_text(running: usize) -> String {
    if running == 1 {
        "1 download is running. It will be paused, and you can resume it later. Quit anyway?"
            .to_owned()
    } else {
        format!(
            "{running} downloads are running. They will be paused, and you can resume them later. Quit anyway?"
        )
    }
}

/// Renders the dialog that asks before the app quits with downloads running.
#[component]
pub fn QuitConfirm(
    running: usize,
    on_confirm: EventHandler<()>,
    on_close: EventHandler<()>,
) -> Element {
    let text = quit_text(running);

    rsx! {
        Overlay {
            on_close,
            form {
                class: "dialog dialog-confirm",
                role: "alertdialog",
                "aria-modal": "true",
                "aria-labelledby": "quit-title",
                "aria-describedby": "quit-text",
                onsubmit: move |event| {
                    event.prevent_default();
                    on_confirm.call(());
                },
                h2 { id: "quit-title", class: "dialog-title", "Quit FetchStorm?" }
                p { id: "quit-text", class: "dialog-hint", "{text}" }
                div { class: "dialog-actions",
                    // Focus starts on Cancel, so a stray Enter does not quit.
                    button {
                        class: "btn",
                        r#type: "button",
                        autofocus: true,
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button { class: "btn btn-danger", r#type: "submit", "Quit" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::quit_text;

    #[test]
    fn one_download_uses_the_singular() {
        assert_eq!(
            quit_text(1),
            "1 download is running. It will be paused, and you can resume it later. Quit anyway?"
        );
    }

    #[test]
    fn several_downloads_use_the_plural() {
        assert_eq!(
            quit_text(2),
            "2 downloads are running. They will be paused, and you can resume them later. Quit anyway?"
        );
    }
}
