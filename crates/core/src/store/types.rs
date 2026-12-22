//! Public data and error types of the store.

use std::path::PathBuf;

use thiserror::Error;

use crate::engine::Segment;

/// What a paused or failed download needs to continue where it stopped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResumeState {
    /// HTTP validator (`ETag` or `Last-Modified`) of the partial file, if the server gave one.
    pub validator: Option<String>,
    /// Byte ranges and how much of each is saved.
    pub segments: Vec<Segment>,
}

/// Errors of the `Store`.
#[derive(Debug, Error)]
pub enum StoreError {
    /// SQLite reported an error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// The folder of the database file could not be created.
    #[error("cannot create data folder {path}: {source}")]
    CreateDir {
        path: PathBuf,
        source: std::io::Error,
    },
    /// A stored or given value is outside what the app accepts.
    #[error("stored value is not valid: {column} = {value}")]
    InvalidValue { column: &'static str, value: String },
    /// The database was written by a newer app version.
    #[error("database version {found} is newer than this app supports ({supported})")]
    UnsupportedVersion { found: i64, supported: i64 },
    /// No row has this id.
    #[error("no download with id {0}")]
    NotFound(i64),
}

/// Result type of the store.
pub type Result<T> = std::result::Result<T, StoreError>;
