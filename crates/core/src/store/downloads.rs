//! Download rows: insert, update, list, delete and queue state changes.

use rusqlite::params;

use super::constants::DOWNLOAD_COLUMNS;
use super::rows::{read_download, video_columns};
use super::sql::{not_found_or_sqlite, require_changed, to_sql_bytes, unix_now};
use super::types::{Result, StoreError};
use super::Store;
use crate::checksum::Checksum;
use crate::model::{Download, NewDownload, Priority, Status, QUEUE_PAUSE_NOTE};
use crate::torrent::encode_indexes;

impl Store {
    /// Stores a new queued download and returns its id.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn insert(&self, new: &NewDownload) -> Result<i64> {
        let video = video_columns(new.video.as_ref());
        let torrent = new.torrent.as_ref();
        self.conn.execute(
            "INSERT INTO downloads
                (url, file_name, save_dir, total_bytes, downloaded_bytes, status,
                 priority, priority_rank, engine, created_at,
                 video_format, video_max_height, video_audio_kbps,
                 video_sub_tracks, video_sub_embed, video_audio,
                 torrent_hash, torrent_files, torrent_bytes, checksum)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                new.url,
                new.file_name,
                new.save_dir.to_string_lossy(),
                new.total_bytes.map(to_sql_bytes),
                Status::Queued.as_str(),
                new.priority.as_str(),
                new.priority.rank(),
                new.engine.as_str(),
                new.created_at,
                video.format,
                video.max_height,
                video.audio_kbps,
                video.sub_tracks,
                video.sub_embed,
                video.audio,
                torrent.map(|t| t.info_hash.as_str()),
                torrent.map(|t| encode_indexes(&t.files)),
                torrent.map(|t| t.bytes.as_slice()),
                new.checksum.as_ref().map(Checksum::to_string),
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Sets the status. Pass an error message only for `Status::Failed`.
    ///
    /// A `Status::Completed` row also gets its finish time.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn update_status(&self, id: i64, status: Status, error: Option<&str>) -> Result<()> {
        // Only a completed row has a finish time. Any other status clears it.
        let finished_at = (status == Status::Completed).then(unix_now);
        self.execute_for_row(
            "UPDATE downloads SET status = ?1, error = ?2, finished_at = ?3 WHERE id = ?4",
            params![status.as_str(), error, finished_at, id],
            id,
        )
    }

    /// Adds the seconds one run of the download took to the time kept on the row.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn add_active_secs(&self, id: i64, secs: u64) -> Result<()> {
        self.execute_for_row(
            "UPDATE downloads SET active_secs = active_secs + ?1 WHERE id = ?2",
            params![to_sql_bytes(secs), id],
            id,
        )
    }

    /// Saves the downloaded byte count and the total size, if known.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn update_progress(
        &self,
        id: i64,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    ) -> Result<()> {
        self.execute_for_row(
            "UPDATE downloads SET downloaded_bytes = ?1, total_bytes = ?2 WHERE id = ?3",
            params![
                to_sql_bytes(downloaded_bytes),
                total_bytes.map(to_sql_bytes),
                id
            ],
            id,
        )
    }

    /// Renames the stored file. The name can change when the wanted one is taken at
    /// the end of a download.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn update_file_name(&self, id: i64, file_name: &str) -> Result<()> {
        self.execute_for_row(
            "UPDATE downloads SET file_name = ?1 WHERE id = ?2",
            params![file_name, id],
            id,
        )
    }

    /// Points an unfinished download at a new link. The saved segments stay, so the
    /// download continues where it stopped.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn update_url(&self, id: i64, url: &str) -> Result<()> {
        self.execute_for_row(
            "UPDATE downloads SET url = ?1 WHERE id = ?2",
            params![url, id],
            id,
        )
    }

    /// Records that the finished file matched the checksum of the row.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn set_checksum_verified(&self, id: i64) -> Result<()> {
        self.execute_for_row(
            "UPDATE downloads SET checksum_verified = 1 WHERE id = ?1",
            params![id],
            id,
        )
    }

    /// Marks rows left as `Downloading` by a crash as paused, since no job runs them.
    /// Returns the number of rows changed.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn reset_interrupted(&self) -> Result<usize> {
        // The queue forgets its own pauses on a restart, so the note would be stale.
        self.conn.execute(
            "UPDATE downloads SET error = NULL WHERE status = ?1 AND error = ?2",
            params![Status::Paused.as_str(), QUEUE_PAUSE_NOTE],
        )?;
        Ok(self.conn.execute(
            "UPDATE downloads SET status = ?1 WHERE status = ?2",
            params![Status::Paused.as_str(), Status::Downloading.as_str()],
        )?)
    }

    /// Returns all downloads, highest priority first, then oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or a stored value is not valid.
    pub fn list(&self) -> Result<Vec<Download>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {DOWNLOAD_COLUMNS}
             FROM downloads ORDER BY priority_rank, created_at, id"
        ))?;
        let rows = statement.query_map([], read_download)?;
        rows.map(|row| row?).collect()
    }

    /// Deletes a download and its saved segments.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn delete(&self, id: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM segments WHERE download_id = ?1", params![id])?;
        let changed = tx.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        require_changed(changed, id)?;
        Ok(tx.commit()?)
    }

    /// Returns the saved `.torrent` file of a torrent row.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or a stored value is not valid.
    pub fn torrent_bytes(&self, id: i64) -> Result<Vec<u8>> {
        let bytes = self
            .conn
            .query_row(
                "SELECT torrent_bytes FROM downloads WHERE id = ?1",
                params![id],
                |row| row.get::<_, Option<Vec<u8>>>(0),
            )
            .map_err(not_found_or_sqlite(id))?;
        bytes.ok_or_else(|| StoreError::InvalidValue {
            column: "torrent_bytes",
            value: "missing".to_owned(),
        })
    }

    /// Pauses a queued or running download. Other states stay as they are, so a
    /// download that just finished is never turned back into a paused one.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn pause(&self, id: i64) -> Result<()> {
        // A paused row is included, so a pause by hand clears the note of a queue pause.
        self.conn.execute(
            "UPDATE downloads SET status = ?1, error = NULL WHERE id = ?2 AND status IN (?3, ?4, ?1)",
            params![
                Status::Paused.as_str(),
                id,
                Status::Queued.as_str(),
                Status::Downloading.as_str()
            ],
        )?;
        Ok(())
    }

    /// Puts a paused or failed download back in the queue, for resume and retry.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn requeue(&self, id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE downloads SET status = ?1, error = NULL WHERE id = ?2 AND status IN (?3, ?4)",
            params![
                Status::Queued.as_str(),
                id,
                Status::Paused.as_str(),
                Status::Failed.as_str()
            ],
        )?;
        Ok(())
    }

    /// Changes the queue priority of a download.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub fn set_priority(&self, id: i64, priority: Priority) -> Result<()> {
        self.execute_for_row(
            "UPDATE downloads SET priority = ?1, priority_rank = ?2 WHERE id = ?3",
            params![priority.as_str(), priority.rank(), id],
            id,
        )
    }
}
