//! "Refresh link": swap the address of an unfinished download for a new one.

use dioxus::prelude::*;
use fetchstorm_core::model::Download;

use super::components::overlay::Overlay;
use crate::services::Services;

const URL_PLACEHOLDER: &str = "https://example.com/new-link/file.zip";
const NO_URL_ERROR: &str = "Paste the new link.";
pub(crate) const EXPLANATION: &str = "The new link must give the same file: the same size, and the same ETag or Last-Modified when the server sends one. The download then continues where it stopped.";

/// Renders the dialog that gives an unfinished download a new link.
#[component]
pub fn RefreshDialog(
    services: Services,
    download: Download,
    /// Called once the new link is stored, so the list can reload.
    on_done: EventHandler<()>,
    on_close: EventHandler<()>,
) -> Element {
    let mut url = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut checking = use_signal(|| false);
    // `Some` once the link is stored. Inside, the warning of a weaker check.
    let mut accepted = use_signal(|| None::<Option<String>>);

    let mut submit = {
        let download = download.clone();
        move || {
            let link = url.peek().trim().to_owned();
            if link.is_empty() {
                error.set(Some(NO_URL_ERROR.to_owned()));
                return;
            }
            checking.set(true);
            error.set(None);
            let (services, download) = (services.clone(), download.clone());
            spawn(async move {
                match services.refresh_link(&download, &link).await {
                    Ok(warning) => {
                        accepted.set(Some(warning.map(str::to_owned)));
                        on_done.call(());
                    }
                    Err(message) => error.set(Some(message)),
                }
                checking.set(false);
            });
        }
    };

    let done = accepted().is_some();

    rsx! {
        Overlay {
            on_close,
            form {
                class: "dialog",
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "refresh-title",
                onsubmit: move |event| {
                    event.prevent_default();
                    if !done && !checking() {
                        submit();
                    }
                },
                h2 { id: "refresh-title", class: "dialog-title", "Refresh link" }
                p { class: "dialog-folder", title: "{download.file_name}",
                    "{download.file_name}"
                }
                p { class: "dialog-hint", "{EXPLANATION}" }
                label { class: "dialog-label", r#for: "refresh-url", "New link" }
                input {
                    id: "refresh-url",
                    class: "input",
                    r#type: "url",
                    placeholder: URL_PLACEHOLDER,
                    autofocus: true,
                    spellcheck: "false",
                    disabled: checking() || done,
                    value: "{url}",
                    oninput: move |event| url.set(event.value()),
                }
                if let Some(message) = error() {
                    p { class: "dialog-error", role: "alert", "{message}" }
                }
                if let Some(warning) = accepted() {
                    p { class: "dialog-success", role: "status",
                        "The link was updated. Resume or retry the download to continue."
                    }
                    if let Some(text) = warning {
                        p { class: "dialog-warning", role: "status", "Warning: {text}" }
                    }
                }
                div { class: "dialog-actions",
                    if done {
                        button {
                            class: "btn btn-primary",
                            r#type: "button",
                            onclick: move |_| on_close.call(()),
                            "Done"
                        }
                    } else {
                        button {
                            class: "btn",
                            r#type: "button",
                            onclick: move |_| on_close.call(()),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-primary",
                            r#type: "submit",
                            disabled: checking(),
                            if checking() {
                                "Checking..."
                            } else {
                                "Refresh link"
                            }
                        }
                    }
                }
            }
        }
    }
}
