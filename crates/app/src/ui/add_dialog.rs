//! The add dialog: collects links, checks them and adds the chosen ones.

use std::path::PathBuf;

use dioxus::core::Task;
use dioxus::prelude::*;
use fetchstorm_core::check::MAX_LINKS;
use fetchstorm_core::pattern::expand_links;

use super::add_plan::{items, remove_added, AddItem, CheckRow};
use super::check_row::CheckRowView;
use super::components::overlay::Overlay;
use super::page_links::{append_links, PageLinksDialog};
use crate::folder_picker::pick_folder;
use crate::services::Services;
use crate::torrent_picker::pick_torrent_file;

const LINKS_PLACEHOLDER: &str = "Paste links here, one per line";
const NO_FOLDER_TEXT: &str = "No download folder found";
const NO_FOLDER_ERROR: &str = "Choose a download folder first.";
const NO_LINKS_ERROR: &str = "Paste at least one link.";
const NOTHING_TO_ADD_ERROR: &str = "No checked link can be added.";
const CHECKSUM_ERROR: &str = "Fix the checksum fields first.";

/// The hint under the links box, for example "200 links".
fn link_count_text(count: usize) -> String {
    match count {
        1 => "1 link".to_owned(),
        n => format!("{n} links"),
    }
}

/// Reads a .torrent file and adds its row. A bad file shows its error in the dialog.
async fn load_torrent_file(
    services: &Services,
    path: PathBuf,
    mut local_files: Signal<Vec<CheckRow>>,
    mut error: Signal<Option<String>>,
) {
    match services.read_torrent_file(path.clone()).await {
        Ok(meta) => {
            error.set(None);
            local_files.write().push(CheckRow::from_torrent_file(
                &path.display().to_string(),
                meta,
            ));
        }
        Err(message) => error.set(Some(message)),
    }
}

/// Renders the dialog that checks pasted links and adds them to the queue.
#[component]
pub fn AddDialog(
    services: Services,
    /// The default folder. The user can change it for these downloads only.
    save_dir: Option<PathBuf>,
    /// Links to put in the box at the start, for example the ones the browser sent.
    /// They still go through "Check links".
    initial_links: Option<String>,
    /// .torrent files to open at the start, for example the ones the user dropped.
    initial_torrents: Vec<PathBuf>,
    /// Called when at least one download was stored, so the list can reload.
    on_added: EventHandler<()>,
    on_close: EventHandler<()>,
) -> Element {
    let mut text = use_signal(|| initial_links.clone().unwrap_or_default());
    // Local .torrent files are read at once, so they skip the link check.
    let mut local_files = use_signal(Vec::<CheckRow>::new);
    // `None` while the user is still typing links. `Some` is the review step.
    let mut rows = use_signal(|| None::<Vec<CheckRow>>);
    let mut error = use_signal(|| None::<String>);
    let mut adding = use_signal(|| false);
    let mut page_mode = use_signal(|| false);
    let mut check_task = use_signal(|| None::<Task>);
    let mut folder = use_signal(|| save_dir.clone());
    let folder_text = folder().map_or_else(
        || NO_FOLDER_TEXT.to_owned(),
        |dir| dir.display().to_string(),
    );

    let mut start_check = {
        let services = services.clone();
        move || {
            // The box already shows the reason when a pattern is refused.
            let Ok(links) = expand_links(&text(), MAX_LINKS) else {
                return;
            };
            if links.is_empty() && local_files.peek().is_empty() {
                error.set(Some(NO_LINKS_ERROR.to_owned()));
                return;
            }
            error.set(None);
            // The files come last, so a check result's index still points at its link.
            let mut list: Vec<CheckRow> = links.iter().cloned().map(CheckRow::pending).collect();
            list.extend(local_files.peek().iter().cloned());
            rows.set(Some(list));
            if links.is_empty() {
                return;
            }
            let mut results = services.check_links(links);
            let task = spawn(async move {
                while let Some((index, check)) = results.recv().await {
                    if let Some(row) = rows.write().as_mut().and_then(|list| list.get_mut(index)) {
                        row.finish(check);
                    }
                }
            });
            check_task.set(Some(task));
        }
    };

    let mut add_all = {
        let services = services.clone();
        move || {
            let Some(list) = rows() else {
                return;
            };
            let Some(dir) = folder() else {
                error.set(Some(NO_FOLDER_ERROR.to_owned()));
                return;
            };
            if list.iter().any(|row| row.checksum_error().is_some()) {
                error.set(Some(CHECKSUM_ERROR.to_owned()));
                return;
            }
            let plan = items(&list);
            if plan.is_empty() {
                error.set(Some(NOTHING_TO_ADD_ERROR.to_owned()));
                return;
            }
            adding.set(true);
            error.set(None);
            let services = services.clone();
            spawn(async move {
                let mut tried = Vec::new();
                let mut failures = Vec::new();
                for (index, item) in plan {
                    if !tried.contains(&index) {
                        tried.push(index);
                    }
                    let result = match &item {
                        AddItem::Http { url, checksum } => {
                            services.add(url, &dir, checksum.clone()).await
                        }
                        AddItem::Video(request) => services.add_video(request, &dir).await,
                        AddItem::Torrent(request) => services.add_torrent(request, &dir).await,
                    };
                    if let Err(message) = result {
                        failures.push((index, message));
                    }
                }
                adding.set(false);
                on_added.call(());
                if failures.is_empty() {
                    on_close.call(());
                    return;
                }
                // Keep the failed rows, so a retry does not add the others twice.
                error.set(Some(format!(
                    "{} link(s) could not be added.",
                    failures.len()
                )));
                if let Some(list) = rows.write().as_mut() {
                    remove_added(list, &tried, &failures);
                }
            });
        }
    };

    // Opens the dropped .torrent files one after the other, so their rows keep the drop order.
    use_future({
        let services = services.clone();
        move || {
            let services = services.clone();
            let paths = initial_torrents.clone();
            async move {
                for path in paths {
                    load_torrent_file(&services, path, local_files, error).await;
                }
            }
        }
    });

    let open_torrent_file = {
        let services = services.clone();
        move |_| {
            let services = services.clone();
            spawn(async move {
                if let Some(path) = pick_torrent_file().await {
                    load_torrent_file(&services, path, local_files, error).await;
                }
            });
        }
    };

    let review = rows();
    let checking = review
        .as_ref()
        .is_some_and(|list| list.iter().any(CheckRow::is_pending));
    let count = review.as_ref().map_or(0, |list| items(list).len());
    let checksum_blocked = review
        .as_ref()
        .is_some_and(|list| list.iter().any(|row| row.checksum_error().is_some()));
    let expansion = expand_links(&text(), MAX_LINKS);
    let dialog_class = if review.is_some() {
        "dialog dialog-wide"
    } else {
        "dialog"
    };
    let add_label = match (adding(), count) {
        (true, _) => "Adding...".to_owned(),
        (false, 1) => "Add 1 download".to_owned(),
        (false, n) => format!("Add {n} downloads"),
    };

    rsx! {
        Overlay {
            on_close,
            if page_mode() {
                PageLinksDialog {
                    services: services.clone(),
                    on_use: move |links: Vec<String>| {
                        let merged = append_links(&text.peek(), &links);
                        text.set(merged);
                        page_mode.set(false);
                    },
                    on_back: move |()| page_mode.set(false),
                }
            }
            form {
                class: "{dialog_class}",
                // Hidden, not removed, so the typed links stay while the page dialog is open.
                hidden: page_mode(),
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "add-title",
                onsubmit: move |event| {
                    event.prevent_default();
                    if rows.peek().is_none() {
                        start_check();
                    } else {
                        add_all();
                    }
                },
                h2 { id: "add-title", class: "dialog-title", "Add links" }
                if let Some(list) = review {
                    div { class: "check-list",
                        for (index , row) in list.into_iter().enumerate() {
                            CheckRowView {
                                key: "{index}",
                                index,
                                row,
                                rows,
                                disabled: adding(),
                            }
                        }
                    }
                } else {
                    label { class: "dialog-label", r#for: "add-links", "Links" }
                    textarea {
                        id: "add-links",
                        class: "input textarea",
                        rows: "7",
                        placeholder: LINKS_PLACEHOLDER,
                        autofocus: true,
                        spellcheck: "false",
                        value: "{text}",
                        oninput: move |event| text.set(event.value()),
                    }
                    match expansion {
                        Ok(links) if !links.is_empty() => rsx! {
                            p { class: "dialog-hint", "{link_count_text(links.len())}" }
                        },
                        Ok(_) => rsx! {},
                        Err(problem) => rsx! {
                            p { class: "dialog-error", role: "alert", "{problem}" }
                        },
                    }
                    for (position , file) in local_files().into_iter().enumerate() {
                        div { class: "dialog-folder-row", key: "{position}",
                            p { class: "dialog-folder", "Torrent file: {file.url}" }
                            button {
                                class: "btn",
                                r#type: "button",
                                onclick: move |_| {
                                    local_files.write().remove(position);
                                },
                                "Remove"
                            }
                        }
                    }
                    div { class: "dialog-tools",
                        button {
                            class: "btn",
                            r#type: "button",
                            onclick: move |_| page_mode.set(true),
                            "Add from page"
                        }
                        button {
                            class: "btn",
                            r#type: "button",
                            onclick: open_torrent_file,
                            "Open .torrent file"
                        }
                    }
                }
                if let Some(message) = error() {
                    p { class: "dialog-error", role: "alert", "{message}" }
                }
                div { class: "dialog-folder-row",
                    p { class: "dialog-folder", "Save to: {folder_text}" }
                    button {
                        class: "btn",
                        r#type: "button",
                        disabled: adding(),
                        onclick: move |_| {
                            spawn(async move {
                                if let Some(dir) = pick_folder(folder().as_deref()).await {
                                    folder.set(Some(dir));
                                }
                            });
                        },
                        "Change"
                    }
                }
                div { class: "dialog-actions",
                    button {
                        class: "btn",
                        r#type: "button",
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    if rows.peek().is_some() {
                        button {
                            class: "btn",
                            r#type: "button",
                            disabled: adding(),
                            onclick: move |_| {
                                if let Some(task) = check_task.write().take() {
                                    task.cancel();
                                }
                                rows.set(None);
                                error.set(None);
                            },
                            "Back"
                        }
                        button {
                            class: "btn btn-primary",
                            r#type: "submit",
                            disabled: checking || adding() || count == 0 || checksum_blocked,
                            "{add_label}"
                        }
                    } else {
                        button { class: "btn btn-primary", r#type: "submit", "Check links" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hint_counts_links() {
        assert_eq!(link_count_text(1), "1 link");
        assert_eq!(link_count_text(200), "200 links");
    }
}
