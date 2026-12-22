//! The header above the list: title, search, bulk actions and the add button.

use dioxus::prelude::*;

use super::components::icon::{Icon, PAUSE, RESUME, SEARCH};
use super::components::icon_button::IconButton;

/// Renders the title, search box and bulk actions above the list.
#[component]
pub fn Header(
    title: String,
    count: usize,
    query: Signal<String>,
    on_add: EventHandler<()>,
    on_pause_all: EventHandler<()>,
    on_resume_all: EventHandler<()>,
) -> Element {
    rsx! {
        header { class: "header",
            div { class: "header-title",
                h1 { class: "view-title", "{title}" }
                span { class: "view-count", "{count}" }
            }
            label { class: "search",
                Icon { path: SEARCH, size: 16 }
                input {
                    class: "search-input",
                    r#type: "search",
                    aria_label: "Search downloads by file name",
                    placeholder: "Search files",
                    spellcheck: "false",
                    value: "{query}",
                    oninput: move |event| query.set(event.value()),
                    onkeydown: move |event| {
                        if event.key() == Key::Escape {
                            query.set(String::new());
                        }
                    },
                }
            }
            div { class: "header-actions", role: "group", aria_label: "Whole queue",
                IconButton { icon: PAUSE, label: "Pause all", onclick: on_pause_all }
                IconButton { icon: RESUME, label: "Resume all", onclick: on_resume_all }
            }
            button {
                class: "btn btn-primary",
                r#type: "button",
                onclick: move |_| on_add.call(()),
                span { class: "plus", aria_hidden: "true", "+" }
                "Add links"
            }
        }
    }
}
