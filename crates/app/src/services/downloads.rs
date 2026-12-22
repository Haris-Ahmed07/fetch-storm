//! Adding, inspecting and deleting HTTP downloads.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fetchstorm_core::category::Category;
use fetchstorm_core::check::{self, LinkCheck};
use fetchstorm_core::checksum::{hash_file, Checksum, HashKind};
use fetchstorm_core::engine::{lock_store, part_path, DownloadPlan};
use fetchstorm_core::model::{
    Download, Engine as EngineKind, HistoryEntry, NewDownload, Priority, Status,
};
use tokio::sync::mpsc;

use super::constants::REFRESH_NOT_ALLOWED;
use super::types::Services;
use super::unix_now;

impl Services {
    /// All downloads, in queue order.
    pub fn list(&self) -> Result<Vec<Download>, String> {
        lock_store(&self.store).list().map_err(|e| e.to_string())
    }

    /// Finished downloads, newest first.
    pub fn history(&self) -> Result<Vec<HistoryEntry>, String> {
        lock_store(&self.store).history().map_err(|e| e.to_string())
    }

    /// Probes the link and stores a queued row. The queue starts it when a slot is free.
    pub async fn add(
        &self,
        input: &str,
        save_dir: &Path,
        checksum: Option<Checksum>,
    ) -> Result<(), String> {
        // Check the folder first, so a bad folder fails before any network request.
        self.check_folder(save_dir).await?;
        let engine = self.engine.clone();
        let link = input.to_owned();
        let probe = self.run(async move { engine.probe(&link).await }).await?;

        // The probe tells the file name, so the category is known before the file is reserved.
        let category = Category::of_new(EngineKind::Http, &probe.file_name, None);
        let dir = self.target_dir(save_dir, category).await?;
        let engine = self.engine.clone();
        let target = dir.clone();
        let plan = self
            .run_blocking(move || engine.prepare(&probe, &target))
            .await?;

        let saved = {
            let store = lock_store(&self.store);
            store
                .insert(&NewDownload {
                    url: input.trim().to_owned(),
                    file_name: plan.file_name(),
                    save_dir: dir,
                    total_bytes: plan.total_bytes,
                    priority: Priority::Normal,
                    engine: EngineKind::Http,
                    video: None,
                    torrent: None,
                    created_at: unix_now(),
                    checksum,
                })
                .and_then(|id| {
                    store
                        .save_resume_state(id, plan.validator.as_deref(), &plan.segments)
                        .inspect_err(|_| drop(store.delete(id)))
                })
        };
        if let Err(error) = saved {
            self.discard_reservation(&plan).await;
            return Err(error.to_string());
        }
        Ok(())
    }

    /// The http and https links of a web page, for the "Add from page" step.
    pub async fn fetch_page_links(&self, input: &str) -> Result<Vec<String>, String> {
        let engine = self.engine.clone();
        let page = input.to_owned();
        self.run(async move { engine.fetch_page_links(&page).await })
            .await
    }

    /// Points an unfinished HTTP download at a new link, after the new link is shown
    /// to serve the same file. The saved segments stay, so a resume continues where
    /// it stopped. A running download is paused first and stays paused.
    ///
    /// `Ok(Some(text))` means the link was taken on a weaker check. Show the text.
    pub async fn refresh_link(
        &self,
        download: &Download,
        input: &str,
    ) -> Result<Option<&'static str>, String> {
        if download.engine != EngineKind::Http || download.status == Status::Completed {
            return Err(REFRESH_NOT_ALLOWED.to_owned());
        }
        let (store, id) = (Arc::clone(&self.store), download.id);
        let state = self
            .run_blocking(move || lock_store(&store).resume_state(id))
            .await?;
        let (engine, link, total) = (self.engine.clone(), input.to_owned(), download.total_bytes);
        let accepted = self
            .run(async move {
                engine
                    .refresh_link(&link, total, state.validator.as_deref())
                    .await
            })
            .await?;
        // The probe passed, so a running job is stopped now. It saves its segments on the way.
        self.pause(id).await?;
        lock_store(&self.store)
            .update_url(id, accepted.url.as_str())
            .map_err(|e| e.to_string())?;
        Ok(accepted.warning)
    }

    /// The SHA-256 of a finished file, as lower case hex.
    pub async fn sha256(&self, download: &Download) -> Result<String, String> {
        let path = download.save_dir.join(&download.file_name);
        self.run_blocking(move || {
            if !path.is_file() {
                return Err(format!("The file is not on disk: {}", path.display()));
            }
            hash_file(&path, HashKind::Sha256)
                .map_err(|e| format!("Cannot read {}: {e}", path.display()))
        })
        .await
    }

    /// Probes every link, at most four at once. Each result comes with its link's index.
    pub fn check_links(&self, links: Vec<String>) -> mpsc::Receiver<(usize, LinkCheck)> {
        check::spawn_checks(
            &self.handle,
            self.engine.clone(),
            self.torrents.clone(),
            self.tool_dirs.clone(),
            self.cookie_browser(),
            links,
        )
    }

    /// Stops the download if it runs and removes the row. The finished file stays.
    ///
    /// `Ok(Some(text))` means the row is gone but the part file could not be removed.
    pub async fn delete(&self, download: &Download) -> Result<Option<String>, String> {
        self.queue_paused.borrow_mut().remove(&download.id);
        // Wait, so the part file is closed before it is removed (Windows needs this).
        self.stop_job(download.id).await;
        let notice = if let Some(torrent) = &download.torrent {
            // The files are the download itself, so they stay, finished or not.
            self.torrents
                .remove(&torrent.info_hash)
                .await
                .err()
                .map(|error| error.to_string())
        } else if download.status == Status::Completed {
            None
        } else {
            let part = part_path(&download.save_dir.join(&download.file_name));
            self.remove_file_if_present(part).await.err()
        };
        lock_store(&self.store)
            .delete(download.id)
            .map_err(|e| e.to_string())?;
        Ok(notice)
    }

    /// Removes the empty file that `add` reserved for a download that was not stored.
    async fn discard_reservation(&self, plan: &DownloadPlan) {
        // The reservation is an empty file, so a failed cleanup loses nothing.
        drop(self.remove_file_if_present(plan.part_path.clone()).await);
    }

    /// Removes a file off the UI thread. A missing file is not an error.
    async fn remove_file_if_present(&self, path: PathBuf) -> Result<(), String> {
        let task = self.handle.spawn(async move {
            match tokio::fs::remove_file(&path).await {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(format!("Cannot remove {}: {error}", path.display())),
            }
        });
        task.await.map_err(|e| e.to_string())?
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::checksum::Checksum;
    use fetchstorm_core::store::Store;

    use super::super::test_support::*;
    use super::*;

    #[tokio::test]
    async fn delete_removes_the_part_file_of_an_unfinished_download() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open_in_memory().expect("store");
        let download = insert_row(&store, dir.path(), "a.zip");
        let part = dir.path().join("a.zip.part");
        std::fs::write(&part, b"partial").expect("write part");
        let services = services_with(store);

        let notice = services.delete(&download).await.expect("delete");

        assert_eq!(notice, None);
        assert!(!part.exists());
        assert!(services.list().expect("list").is_empty());
    }

    #[tokio::test]
    async fn delete_keeps_files_of_a_completed_download() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open_in_memory().expect("store");
        let mut download = insert_row(&store, dir.path(), "a.zip");
        store
            .update_status(download.id, Status::Completed, None)
            .expect("update");
        download.status = Status::Completed;
        let finished = dir.path().join("a.zip");
        let stray_part = dir.path().join("a.zip.part");
        std::fs::write(&finished, b"done").expect("write file");
        std::fs::write(&stray_part, b"x").expect("write part");
        let services = services_with(store);

        services.delete(&download).await.expect("delete");

        assert!(finished.exists());
        assert!(stray_part.exists());
        assert!(services.list().expect("list").is_empty());
    }

    #[tokio::test]
    async fn delete_still_removes_the_row_when_the_part_file_cannot_be_removed() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open_in_memory().expect("store");
        let download = insert_row(&store, dir.path(), "a.zip");
        // A folder with this name makes remove_file fail.
        std::fs::create_dir(dir.path().join("a.zip.part")).expect("create dir");
        let services = services_with(store);

        let notice = services.delete(&download).await.expect("delete");

        assert!(notice.is_some());
        assert!(services.list().expect("list").is_empty());
    }

    #[tokio::test]
    async fn sha256_of_hashes_the_finished_file() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open_in_memory().expect("store");
        let download = insert_row(&store, dir.path(), "a.txt");
        std::fs::write(dir.path().join("a.txt"), b"abc").expect("write file");
        let services = services_with(store);

        let hash = services.sha256(&download).await.expect("hash");

        assert_eq!(
            hash,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[tokio::test]
    async fn sha256_of_a_missing_file_says_so() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open_in_memory().expect("store");
        let download = insert_row(&store, dir.path(), "gone.txt");
        let services = services_with(store);

        let error = services.sha256(&download).await.expect_err("missing");

        assert!(error.contains("not on disk"), "{error}");
    }

    #[tokio::test]
    async fn a_completed_or_non_http_row_cannot_get_a_new_link() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open_in_memory().expect("store");
        let mut done = insert_row(&store, dir.path(), "a.zip");
        done.status = Status::Completed;
        let mut video = insert_row(&store, dir.path(), "b.mp4");
        video.engine = EngineKind::Video;
        let services = services_with(store);

        for download in [&done, &video] {
            let error = services
                .refresh_link(download, "https://example.com/new")
                .await
                .expect_err("refused");
            assert_eq!(error, REFRESH_NOT_ALLOWED);
        }
    }

    #[tokio::test]
    async fn a_bad_new_link_changes_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let store = Store::open_in_memory().expect("store");
        let download = insert_row(&store, dir.path(), "a.zip");
        let services = services_with(store);

        let error = services
            .refresh_link(&download, "ftp://example.com/a.zip")
            .await
            .expect_err("refused");

        assert!(error.contains("http"), "{error}");
        assert_eq!(
            services.list().expect("list")[0].url,
            "http://example.com/a"
        );
    }

    #[tokio::test]
    async fn a_checksum_given_at_add_time_is_stored_with_the_row() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));
        let base = slow_server();
        let checksum = Checksum::parse(&"ab".repeat(32)).expect("checksum");

        services
            .add(&format!("{base}/a.bin"), dir.path(), Some(checksum.clone()))
            .await
            .expect("add");

        let row = services.list().expect("list").remove(0);
        assert_eq!(row.checksum, Some(checksum));
        assert!(!row.checksum_verified);
    }
}
