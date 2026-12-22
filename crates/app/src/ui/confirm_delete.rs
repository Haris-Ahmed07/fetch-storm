//! "Delete download?": the confirmation step before a row is removed.

use dioxus::prelude::*;
use fetchstorm_core::model::{Download, Status};

use super::components::overlay::Overlay;

const KEEPS_FILE: &str = "The file stays on the disk. Only the row is removed.";
const KEEPS_TORRENT_FILES: &str =
    "Downloaded files stay on the disk. The torrent is removed from the list.";
const DELETES_PART_FILE: &str =
    "The download stops and the partly downloaded file is deleted. This cannot be undone.";

/// Returns what deleting `download` does to the files on the disk.
///
/// This mirrors `Services::delete`: torrents and finished files stay, and the
/// part file of an unfinished download is removed.
fn consequence(download: &Download) -> &'static str {
    if download.torrent.is_some() {
        KEEPS_TORRENT_FILES
    } else if download.status == Status::Completed {
        KEEPS_FILE
    } else {
        DELETES_PART_FILE
    }
}

/// Renders the dialog that asks before a download is deleted.
#[component]
pub fn ConfirmDelete(
    download: Download,
    /// Called with the row id once the user confirms.
    on_confirm: EventHandler<i64>,
    on_close: EventHandler<()>,
) -> Element {
    let id = download.id;
    let text = consequence(&download);

    rsx! {
        Overlay {
            on_close,
            form {
                class: "dialog dialog-confirm",
                role: "alertdialog",
                "aria-modal": "true",
                "aria-labelledby": "delete-title",
                "aria-describedby": "delete-text",
                onsubmit: move |event| {
                    event.prevent_default();
                    on_confirm.call(id);
                },
                h2 { id: "delete-title", class: "dialog-title", "Delete download?" }
                p { class: "dialog-folder", title: "{download.file_name}",
                    "{download.file_name}"
                }
                p { id: "delete-text", class: "dialog-hint", "{text}" }
                div { class: "dialog-actions",
                    // Focus starts on Cancel, so a stray Enter does not delete.
                    button {
                        class: "btn",
                        r#type: "button",
                        autofocus: true,
                        onclick: move |_| on_close.call(()),
                        "Cancel"
                    }
                    button { class: "btn btn-danger", r#type: "submit", "Delete" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fetchstorm_core::model::TorrentRef;

    use crate::ui::test_support::sample_download;

    #[test]
    fn unfinished_download_warns_that_the_part_file_goes() {
        let download = sample_download(Status::Downloading);
        assert_eq!(consequence(&download), DELETES_PART_FILE);
    }

    #[test]
    fn finished_download_keeps_the_file() {
        let download = sample_download(Status::Completed);
        assert_eq!(consequence(&download), KEEPS_FILE);
    }

    #[test]
    fn torrent_keeps_its_files_even_unfinished() {
        let mut download = sample_download(Status::Downloading);
        download.torrent = Some(TorrentRef {
            info_hash: "ab".repeat(20),
            files: vec![0],
        });
        assert_eq!(consequence(&download), KEEPS_TORRENT_FILES);
    }
}
