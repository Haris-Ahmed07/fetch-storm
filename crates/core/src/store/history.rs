//! The list of finished downloads.

use rusqlite::params;

use super::constants::DOWNLOAD_COLUMNS;
use super::rows::read_download;
use super::types::Result;
use super::Store;
use crate::model::{HistoryEntry, Status};

impl Store {
    /// Returns finished downloads, newest first.
    ///
    /// # Errors
    ///
    /// Returns `StoreError` when SQLite fails or a stored value is not valid.
    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {DOWNLOAD_COLUMNS}, COALESCE(finished_at, created_at) AS finished_at
             FROM downloads WHERE status = ?1 ORDER BY finished_at DESC, id DESC"
        ))?;
        let rows = statement.query_map(params![Status::Completed.as_str()], |row| {
            let finished_at: i64 = row.get("finished_at")?;
            Ok(read_download(row)?.map(|download| HistoryEntry {
                download,
                finished_at,
            }))
        })?;
        rows.map(|row| row?).collect()
    }
}
