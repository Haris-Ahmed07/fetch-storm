//! Async actions behind the buttons of the window. Each one runs off the UI event
//! handler, so a slow store or file call never blocks a redraw.

use dioxus::prelude::*;
use fetchstorm_core::model::Download;
use fetchstorm_core::update::Release;

use super::types::ListState;
use crate::clipboard;
use crate::services::{Services, StartedJob};

/// Follows one download's events until its job ends, then reloads the list.
/// A finished job frees a slot, so the queue gets another turn.
/// `on_end` gets the row as it is after the job ended.
pub(super) async fn pump_events(
    job: StartedJob,
    services: Services,
    mut list: ListState,
    on_end: Callback<Download>,
) {
    let StartedJob { id, mut events } = job;
    while let Some(event) = events.recv().await {
        // Events repeat the notice, so only write it when it is new.
        if let Some(text) = event
            .notice
            .filter(|t| list.notice.peek().as_deref() != Some(*t))
        {
            list.notice.set(Some(text.to_owned()));
        }
        list.live.write().insert(id, event);
    }
    list.live.write().remove(&id);
    services.release_job(id);
    let listing = services.list();
    if let Some(row) = listing
        .as_ref()
        .ok()
        .and_then(|rows| rows.iter().find(|d| d.id == id))
    {
        on_end.call(row.clone());
    }
    list.downloads.set(listing);
    list.wake_queue();
}

/// Stops the download if it runs, removes the row and clears its selection.
pub(super) async fn delete_download(
    services: Services,
    download: Download,
    mut selected: Signal<Option<i64>>,
    mut list: ListState,
) {
    let id = download.id;
    match services.delete(&download).await {
        Ok(warning) => {
            if selected() == Some(id) {
                selected.set(None);
            }
            list.live.write().remove(&id);
            list.notice.set(warning);
        }
        Err(message) => list.report(message),
    }
    list.reload(&services);
}

/// Pauses one download and gives the queue another turn.
pub(super) async fn pause_download(services: Services, id: i64, mut list: ListState) {
    if let Err(message) = services.pause(id).await {
        list.report(message);
    }
    list.live.write().remove(&id);
    list.reload_and_wake(&services);
}

/// Opens the file manager at the finished file.
pub(super) async fn show_in_folder(download: Download, list: ListState) {
    let file = download.save_dir.join(&download.file_name);
    // The file manager call can block, so keep it off the UI thread.
    let result = tokio::task::spawn_blocking(move || {
        crate::reveal::show_in_folder(&file, &download.save_dir)
    })
    .await
    .unwrap_or_else(|_| Err("Cannot open the file manager".to_owned()));
    if let Err(message) = result {
        list.report(message);
    }
}

/// Hashes the finished file and copies the SHA-256 to the clipboard.
pub(super) async fn copy_sha256(
    services: Services,
    download: Download,
    mut notice: Signal<Option<String>>,
    mut info: Signal<Option<String>>,
) {
    // The clipboard handle belongs to the UI thread, so only the hashing runs elsewhere.
    let copied = match services.sha256(&download).await {
        Ok(hash) => clipboard::copy_text(&hash).map(|()| hash),
        Err(message) => Err(message),
    };
    match copied {
        Ok(hash) => {
            notice.set(None);
            info.set(Some(format!("SHA-256 copied: {hash}")));
        }
        Err(message) => notice.set(Some(message)),
    }
}

/// Opens the release page in the default browser.
pub(super) async fn open_release_page(release: Release, mut notice: Signal<Option<String>>) {
    // Opening the browser can block, so keep it off the UI thread.
    let opened = tokio::task::spawn_blocking(move || open::that(&release.page_url))
        .await
        .map_err(|e| e.to_string())
        .and_then(|result| result.map_err(|e| e.to_string()));
    if let Err(message) = opened {
        notice.set(Some(format!("Cannot open the browser: {message}")));
    }
}
