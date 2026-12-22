//! Adding torrent downloads and starting their jobs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fetchstorm_core::bandwidth::Throttle;
use fetchstorm_core::category::Category;
use fetchstorm_core::engine::{lock_store, RunningJob};
use fetchstorm_core::model::{Download, Engine as EngineKind, NewDownload, NewTorrent, Priority};
use fetchstorm_core::torrent::{self, TorrentJobSpec, TorrentMeta};
use tokio_util::sync::CancellationToken;

use super::constants::{MAX_TORRENT_FILE_BYTES, NO_TORRENT_FILES, TORRENT_ALREADY_ADDED};
use super::types::{Services, TorrentRequest};
use super::unix_now;

impl Services {
    /// Reads a local .torrent file. The disk work runs off the UI thread.
    pub async fn read_torrent_file(&self, path: PathBuf) -> Result<TorrentMeta, String> {
        self.run_blocking(move || {
            let size = std::fs::metadata(&path)
                .map_err(|e| format!("Cannot read {}: {e}", path.display()))?
                .len();
            if size > MAX_TORRENT_FILE_BYTES {
                return Err(format!(
                    "{} is too big for a .torrent file.",
                    path.display()
                ));
            }
            let bytes =
                std::fs::read(&path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
            torrent::parse_torrent_bytes(&bytes).map_err(|e| e.to_string())
        })
        .await
    }

    /// Stores a queued torrent row. The queue starts it when a slot is free.
    pub async fn add_torrent(
        &self,
        request: &TorrentRequest,
        save_dir: &Path,
    ) -> Result<(), String> {
        self.check_folder(save_dir).await?;
        if request.files.is_empty() {
            return Err(NO_TORRENT_FILES.to_owned());
        }
        let dir = self
            .target_dir(
                save_dir,
                Category::of_new(EngineKind::Torrent, &request.meta.name, None),
            )
            .await?;
        let store = lock_store(&self.store);
        // The session knows a torrent by its hash, so a second row would fight the first.
        let known = store.list().map_err(|e| e.to_string())?.iter().any(|row| {
            row.torrent
                .as_ref()
                .is_some_and(|t| t.info_hash == request.meta.info_hash)
        });
        if known {
            return Err(TORRENT_ALREADY_ADDED.to_owned());
        }
        store
            .insert(&NewDownload {
                url: request.source.clone(),
                file_name: request.meta.name.clone(),
                save_dir: dir,
                total_bytes: Some(request.meta.size_of(&request.files)),
                priority: Priority::Normal,
                engine: EngineKind::Torrent,
                video: None,
                torrent: Some(NewTorrent {
                    info_hash: request.meta.info_hash.clone(),
                    files: request.files.clone(),
                    bytes: request.meta.bytes.clone(),
                }),
                created_at: unix_now(),
                checksum: None,
            })
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Starts the torrent job of a row.
    pub(super) async fn spawn_torrent(
        &self,
        row: &Download,
        cancel: CancellationToken,
        throttle: Arc<Throttle>,
    ) -> Result<RunningJob, String> {
        let wanted = row
            .torrent
            .clone()
            .ok_or_else(|| "this torrent download has no torrent details saved".to_owned())?;
        let (store, id) = (Arc::clone(&self.store), row.id);
        let (torrent_bytes, stop_sharing_when_done) = self
            .run_blocking(move || {
                let store = lock_store(&store);
                // A failed read of the setting keeps the safe default: stop sharing.
                let stop = store.stop_sharing_when_done().unwrap_or(true);
                store.torrent_bytes(id).map(|bytes| (bytes, stop))
            })
            .await?;
        let spec = TorrentJobSpec {
            torrent_bytes,
            save_dir: row.save_dir.clone(),
            files: wanted.files,
            stop_sharing_when_done,
            initial_peers: Vec::new(),
        };
        torrent::spawn_torrent_job(
            &self.handle,
            self.torrents.clone(),
            Arc::clone(&self.store),
            row.id,
            spec,
            cancel,
            throttle,
        )
        .await
        .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::{Engine as EngineKind, Status};
    use fetchstorm_core::store::Store;

    use super::super::test_support::{services_with, torrent_request};
    use super::*;

    #[tokio::test]
    async fn a_torrent_is_stored_as_a_queued_row_with_its_choice() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));

        services
            .add_torrent(&torrent_request(vec![1]), dir.path())
            .await
            .expect("add");

        let rows = services.list().expect("list");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].engine, EngineKind::Torrent);
        assert_eq!(rows[0].status, Status::Queued);
        assert_eq!(rows[0].file_name, "pack");
        assert_eq!(rows[0].total_bytes, Some(10));
        assert_eq!(rows[0].save_dir, dir.path());
        let torrent = rows[0].torrent.clone().expect("torrent");
        assert_eq!(torrent.files, [1]);
        let bytes = lock_store(&services.store)
            .torrent_bytes(rows[0].id)
            .expect("bytes");
        assert_eq!(bytes, [1, 2, 3]);
    }

    #[tokio::test]
    async fn the_same_torrent_cannot_be_added_twice() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));
        let request = torrent_request(vec![0, 1]);

        services
            .add_torrent(&request, dir.path())
            .await
            .expect("add");
        let again = services.add_torrent(&request, dir.path()).await;

        assert_eq!(again, Err(TORRENT_ALREADY_ADDED.to_owned()));
        assert_eq!(services.list().expect("list").len(), 1);
    }

    #[tokio::test]
    async fn a_torrent_without_checked_files_is_refused() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));

        let result = services
            .add_torrent(&torrent_request(Vec::new()), dir.path())
            .await;

        assert_eq!(result, Err(NO_TORRENT_FILES.to_owned()));
        assert!(services.list().expect("list").is_empty());
    }

    #[tokio::test]
    async fn a_torrent_row_is_paused_and_resumed_like_any_other() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));
        services
            .add_torrent(&torrent_request(vec![0]), dir.path())
            .await
            .expect("add");
        let id = services.list().expect("list")[0].id;

        services.pause(id).await.expect("pause");
        assert_eq!(services.list().expect("list")[0].status, Status::Paused);
        services.resume(id).expect("resume");
        assert_eq!(services.list().expect("list")[0].status, Status::Queued);
    }

    #[tokio::test]
    async fn a_local_torrent_file_is_read_and_a_bad_one_is_refused() {
        let dir = tempfile::tempdir().expect("temp dir");
        let services = services_with(Store::open_in_memory().expect("store"));
        let good = dir.path().join("pack.torrent");
        std::fs::write(
            &good,
            include_bytes!("../../../core/src/torrent/fixtures/multi.torrent"),
        )
        .expect("write");
        let bad = dir.path().join("bad.torrent");
        std::fs::write(&bad, b"not a torrent").expect("write");

        let meta = services.read_torrent_file(good).await.expect("read");

        assert_eq!(meta.name, "pack");
        assert_eq!(meta.files.len(), 2);
        let refused = services.read_torrent_file(bad).await;
        assert!(refused.is_err_and(|message| message.contains("not a valid .torrent file")));
        let missing = services.read_torrent_file(dir.path().join("none")).await;
        assert!(missing.is_err_and(|message| message.contains("Cannot read")));
    }
}
