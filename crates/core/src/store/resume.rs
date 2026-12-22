//! Resume data of unfinished downloads: the validator and the saved segments.

use rusqlite::params;

use super::sql::{from_sql_bytes, not_found_or_sqlite, require_changed, to_sql_bytes};
use super::types::{Result, ResumeState};
use super::Store;
use crate::engine::Segment;

impl Store {
    /// Replaces the saved validator and segments in one transaction.
    ///
    /// # Errors
    ///
    /// Returns `StoreError` when SQLite fails or no row has this id.
    pub fn save_resume_state(
        &self,
        id: i64,
        validator: Option<&str>,
        segments: &[Segment],
    ) -> Result<()> {
        // One transaction, so a crash never leaves a validator with half its segments.
        let tx = self.conn.unchecked_transaction()?;
        let changed = tx.execute(
            "UPDATE downloads SET validator = ?1 WHERE id = ?2",
            params![validator, id],
        )?;
        require_changed(changed, id)?;
        // Segments are replaced as a whole, never patched.
        tx.execute("DELETE FROM segments WHERE download_id = ?1", params![id])?;
        for (position, segment) in segments.iter().enumerate() {
            tx.execute(
                "INSERT INTO segments (download_id, position, start_byte, end_byte, downloaded)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    id,
                    position as i64,
                    to_sql_bytes(segment.start),
                    segment.end.map(to_sql_bytes),
                    to_sql_bytes(segment.downloaded),
                ],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// Returns the saved validator and segments of a download.
    ///
    /// # Errors
    ///
    /// Returns `StoreError::NotFound` when no row has this id.
    pub fn resume_state(&self, id: i64) -> Result<ResumeState> {
        let validator = self
            .conn
            .query_row(
                "SELECT validator FROM downloads WHERE id = ?1",
                params![id],
                |row| row.get::<_, Option<String>>(0),
            )
            .map_err(not_found_or_sqlite(id))?;
        let mut statement = self.conn.prepare(
            "SELECT start_byte, end_byte, downloaded FROM segments
             WHERE download_id = ?1 ORDER BY position",
        )?;
        let segments = statement
            .query_map(params![id], |row| {
                Ok(Segment {
                    start: from_sql_bytes(row.get(0)?),
                    end: row.get::<_, Option<i64>>(1)?.map(from_sql_bytes),
                    downloaded: from_sql_bytes(row.get(2)?),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(ResumeState {
            validator,
            segments,
        })
    }

    /// Deletes the saved segments. A finished download has nothing left to resume.
    ///
    /// # Errors
    ///
    /// Returns `StoreError` when SQLite fails.
    pub fn delete_segments(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM segments WHERE download_id = ?1", params![id])?;
        Ok(())
    }
}
