//! SQLite persistence for downloads, resume state and app settings.

mod connection;
mod constants;
mod downloads;
mod history;
mod migrations;
mod resume;
mod rows;
mod settings;
mod sql;
#[cfg(test)]
mod tests;
mod types;
mod video_text;

pub use connection::Store;
pub use constants::{
    DEFAULT_MAX_PARALLEL, DEFAULT_REMOTE_PORT, MAX_MAX_PARALLEL, MAX_PAIRED_BROWSERS,
    MIN_MAX_PARALLEL, MIN_REMOTE_PORT,
};
pub use types::{Result, ResumeState, StoreError};
