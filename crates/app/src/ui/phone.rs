//! Answers the requests of the phone remote with the window's services.

use std::collections::HashMap;

use dioxus::prelude::*;
use fetchstorm_core::engine::ProgressEvent;
use fetchstorm_core::model::Download;
use fetchstorm_core::remote::{RemoteCommand, RemoteReply, RemoteRequest, RemoteRow};

use crate::services::Services;

const NO_FOLDER: &str = "There is no download folder.";
const NOT_FOUND: &str = "There is no such download.";

/// The list the phone sees. A running row shows its live numbers. No link and no path goes out.
fn phone_rows(downloads: &[Download], live: &HashMap<i64, ProgressEvent>) -> Vec<RemoteRow> {
    downloads
        .iter()
        .map(|download| {
            let event = live.get(&download.id);
            RemoteRow {
                id: download.id,
                name: download.file_name.clone(),
                status: download.status.as_str(),
                downloaded: event.map_or(download.downloaded_bytes, |e| e.downloaded_bytes),
                total: event.and_then(|e| e.total_bytes).or(download.total_bytes),
                speed: event.map_or(0, |e| e.speed_bytes_per_sec),
            }
        })
        .collect()
}

/// Runs one request and sends the result back to the phone.
pub async fn answer(
    request: RemoteRequest,
    services: Services,
    mut live: Signal<HashMap<i64, ProgressEvent>>,
    mut downloads: Signal<Result<Vec<Download>, String>>,
    mut queue_tick: Signal<u32>,
) {
    let RemoteRequest { command, reply } = request;
    let changes_list = !matches!(command, RemoteCommand::List);
    let result = match command {
        RemoteCommand::List => services
            .list()
            .map(|rows| RemoteReply::Rows(phone_rows(&rows, &live.read()))),
        RemoteCommand::Add(urls) => add_links(&services, &urls).await,
        RemoteCommand::Pause(id) => {
            live.write().remove(&id);
            services.pause(id).await.map(|()| RemoteReply::Done)
        }
        RemoteCommand::Resume(id) => services.resume(id).map(|()| RemoteReply::Done),
        RemoteCommand::Delete(id) => {
            live.write().remove(&id);
            delete_row(&services, id).await
        }
    };
    if changes_list {
        downloads.set(services.list());
        queue_tick += 1;
    }
    // The phone may have given up waiting. Then nobody needs the answer.
    drop(reply.send(result));
}

/// The links go through the normal add flow, with the default folder and options.
async fn add_links(services: &Services, urls: &[String]) -> Result<RemoteReply, String> {
    let dir = services
        .default_download_dir()
        .ok_or_else(|| NO_FOLDER.to_owned())?;
    let mut first_error = None;
    for url in urls {
        if let Err(message) = services.add(url, &dir, None).await {
            first_error.get_or_insert(message);
        }
    }
    first_error.map_or(Ok(RemoteReply::Done), Err)
}

/// Removes the row. The finished file is never touched.
async fn delete_row(services: &Services, id: i64) -> Result<RemoteReply, String> {
    let download = services
        .list()?
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| NOT_FOUND.to_owned())?;
    services.delete(&download).await.map(|_| RemoteReply::Done)
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::Status;

    use super::*;
    use crate::ui::test_support::sample_download;

    #[test]
    fn a_running_row_shows_live_numbers_and_others_show_saved_ones() {
        let mut running = sample_download(Status::Downloading);
        running.id = 1;
        let mut paused = sample_download(Status::Paused);
        paused.id = 2;
        paused.downloaded_bytes = 40;
        let live = HashMap::from([(
            1,
            ProgressEvent {
                downloaded_bytes: 60,
                total_bytes: Some(120),
                speed_bytes_per_sec: 9,
                eta_secs: None,
                segments: Vec::new(),
                validator: None,
                notice: None,
                peers: None,
            },
        )]);
        let rows = phone_rows(&[running, paused], &live);
        assert_eq!(
            (rows[0].downloaded, rows[0].total, rows[0].speed),
            (60, Some(120), 9)
        );
        assert_eq!(rows[0].status, "downloading");
        assert_eq!(
            (rows[1].downloaded, rows[1].total, rows[1].speed),
            (40, Some(100), 0)
        );
        assert_eq!(rows[1].name, "a.zip");
    }
}
