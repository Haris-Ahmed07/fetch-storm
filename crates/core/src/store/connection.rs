//! The `Store` handle: opening a database and reading or writing raw settings.

use std::path::Path;
use std::str::FromStr;

use rusqlite::{params, Connection};

use super::constants::{FLAG_OFF, FLAG_ON};
use super::sql::require_changed;
use super::types::{Result, StoreError};

/// SQLite-backed list of downloads and app settings.
///
/// Every method returns [`StoreError::Sqlite`] when SQLite fails.
pub struct Store {
    pub(super) conn: Connection,
}

impl Store {
    /// Opens the database file, creating the folder and tables if needed.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the folder cannot be created, SQLite fails, or the
    /// database was written by a newer app version.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| StoreError::CreateDir {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        Self::from_connection(Connection::open(path)?)
    }

    /// Opens a private in-memory database, for tests.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    /// Wraps a connection and brings its schema up to date.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub(super) fn from_connection(conn: Connection) -> Result<Self> {
        let store = Self { conn };
        store.migrate()?;
        Ok(store)
    }

    /// Returns the raw text of a setting, if it was saved.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub(super) fn setting(&self, key: &str) -> Result<Option<String>> {
        let mut statement = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = statement.query(params![key])?;
        Ok(rows.next()?.map(|row| row.get(0)).transpose()?)
    }

    /// Saves the raw text of a setting, replacing any old value.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub(super) fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// A yes/no setting. `default` applies until the user saves a choice.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub(super) fn flag(&self, key: &str, default: bool) -> Result<bool> {
        Ok(self.setting(key)?.map_or(default, |text| text == FLAG_ON))
    }

    /// Saves a yes/no setting.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub(super) fn set_flag(&self, key: &str, on: bool) -> Result<()> {
        self.set_setting(key, if on { FLAG_ON } else { FLAG_OFF })
    }

    /// Runs one `UPDATE` or `DELETE` that must touch the row `id`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails or no row has this id.
    pub(super) fn execute_for_row(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        id: i64,
    ) -> Result<()> {
        let changed = self.conn.execute(sql, params)?;
        require_changed(changed, id)
    }

    /// Returns a setting parsed from its text. A missing or unparsable value gives `None`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when SQLite fails.
    pub(super) fn parsed_setting<T: FromStr>(&self, key: &str) -> Result<Option<T>> {
        Ok(self.setting(key)?.and_then(|text| text.parse().ok()))
    }
}
