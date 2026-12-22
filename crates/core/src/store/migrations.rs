//! Schema migrations and the version check that applies them.

use super::types::{Result, StoreError};
use super::Store;

/// Each entry upgrades the schema by one version. Never edit an old entry.
pub(super) const MIGRATIONS: [&str; 9] = [
    "CREATE TABLE downloads (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        url TEXT NOT NULL,
        file_name TEXT NOT NULL,
        save_dir TEXT NOT NULL,
        total_bytes INTEGER,
        downloaded_bytes INTEGER NOT NULL DEFAULT 0,
        status TEXT NOT NULL,
        priority TEXT NOT NULL,
        priority_rank INTEGER NOT NULL,
        engine TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        error TEXT
    );
    CREATE INDEX downloads_order ON downloads (priority_rank, created_at);",
    "CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );",
    "ALTER TABLE downloads ADD COLUMN validator TEXT;
    CREATE TABLE segments (
        download_id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        start_byte INTEGER NOT NULL,
        end_byte INTEGER,
        downloaded INTEGER NOT NULL,
        PRIMARY KEY (download_id, position)
    );",
    "ALTER TABLE downloads ADD COLUMN video_format TEXT;
    ALTER TABLE downloads ADD COLUMN video_max_height INTEGER;
    ALTER TABLE downloads ADD COLUMN video_audio_kbps INTEGER;",
    "ALTER TABLE downloads ADD COLUMN torrent_hash TEXT;
    ALTER TABLE downloads ADD COLUMN torrent_files TEXT;
    ALTER TABLE downloads ADD COLUMN torrent_bytes BLOB;",
    "ALTER TABLE downloads ADD COLUMN video_sub_lang TEXT;
    ALTER TABLE downloads ADD COLUMN video_sub_auto INTEGER;
    ALTER TABLE downloads ADD COLUMN video_sub_embed INTEGER;",
    "ALTER TABLE downloads ADD COLUMN checksum TEXT;
    ALTER TABLE downloads ADD COLUMN checksum_verified INTEGER NOT NULL DEFAULT 0;",
    // Rows that finished before this version have no real finish time. The time they
    // were added is the best value left.
    "ALTER TABLE downloads ADD COLUMN finished_at INTEGER;
    UPDATE downloads SET finished_at = created_at WHERE status = 'completed';",
    // Several subtitle languages, an audio choice and the time a download was running. The old single language moves into
    // the new column, with the same auto flag, so old rows keep their meaning.
    "ALTER TABLE downloads ADD COLUMN video_sub_tracks TEXT;
    ALTER TABLE downloads ADD COLUMN video_audio TEXT;
    ALTER TABLE downloads ADD COLUMN active_secs INTEGER NOT NULL DEFAULT 0;
    UPDATE downloads
        SET video_sub_tracks = CASE WHEN video_sub_auto = 1
            THEN 'auto:' || video_sub_lang ELSE video_sub_lang END
        WHERE video_sub_lang IS NOT NULL;",
];

pub(super) const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

impl Store {
    /// Applies the migrations that the database has not seen yet.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub(super) fn migrate(&self) -> Result<()> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::UnsupportedVersion {
                found: version,
                supported: SCHEMA_VERSION,
            });
        }
        if version == SCHEMA_VERSION {
            return Ok(());
        }
        // One transaction so a failed migration never leaves a half-built schema.
        let tx = self.conn.unchecked_transaction()?;
        let applied = usize::try_from(version).unwrap_or(0);
        for migration in &MIGRATIONS[applied..] {
            tx.execute_batch(migration)?;
        }
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        tx.commit()?;
        Ok(())
    }
}
