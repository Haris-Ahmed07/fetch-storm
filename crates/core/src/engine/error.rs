//! The error type of the download engine.

use std::io;

use thiserror::Error;

use crate::store::StoreError;

/// Why a probe or download failed. The message is shown to the user.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("invalid link: {0}")]
    InvalidUrl(String),
    #[error("only http and https links are supported, not {0}")]
    UnsupportedScheme(String),
    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("server replied with status {0}")]
    HttpStatus(u16),
    #[error("server sent a bad range reply: {0}")]
    InvalidRange(String),
    #[error("server ignored the range request")]
    RangeIgnored,
    #[error("connection closed before all data arrived")]
    ShortBody,
    #[error("downloaded {actual} bytes but expected {expected}")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("the file changed on the server while downloading")]
    FileChanged,
    #[error("the new link is not the same file: {0}")]
    DifferentFile(String),
    #[error("the page is bigger than 5 MiB")]
    PageTooBig,
    #[error("the page did not load within {seconds} seconds")]
    PageTimeout { seconds: u64 },
    #[error("not enough disk space: {needed} bytes needed, {available} bytes free")]
    NotEnoughSpace { needed: u64, available: u64 },
    #[error("unsafe file name: {0}")]
    UnsafeFileName(String),
    #[error("no free file name for {0}")]
    NoFreeName(String),
    #[error("file error while trying to {context}: {source}")]
    Io {
        context: &'static str,
        source: io::Error,
    },
    #[error("{0} was not found. Reinstall FetchStorm or put {0} next to the app.")]
    ToolMissing(&'static str),
    #[error("cannot start {tool}: {source}")]
    ToolStart {
        tool: &'static str,
        source: io::Error,
    },
    #[error("{tool} did not answer within {seconds} seconds")]
    ToolTimeout { tool: &'static str, seconds: u64 },
    #[error("{tool} failed: {message}")]
    ToolFailed { tool: &'static str, message: String },
    #[error(
        "Cannot read the {0} login. Close {0}, check that it is installed on this PC, \
         or set \"Video login from browser\" to None in Settings."
    )]
    BrowserCookies(&'static str),
    #[error("cannot read the video details: {0}")]
    VideoInfo(String),
    #[error("this video download has no format options saved")]
    MissingVideoOptions,
    #[error("torrent error: {0}")]
    Torrent(String),
    #[error(
        "The torrent info did not arrive within {seconds} seconds. Check the link and try again."
    )]
    TorrentTimeout { seconds: u64 },
    #[error("download was cancelled")]
    Cancelled,
    #[error("download task failed: {0}")]
    Task(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl EngineError {
    /// Returns `true` for network trouble and server errors that may pass on a later attempt.
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        match self {
            EngineError::Network(error) => !(error.is_builder() || error.is_redirect()),
            // 429 and 408 say "not now": servers send them when many connections of
            // one client run at once, and a later attempt works.
            EngineError::HttpStatus(code) => matches!(*code, 408 | 429) || *code >= 500,
            EngineError::ShortBody => true,
            _ => false,
        }
    }
}

impl From<tokio::task::JoinError> for EngineError {
    /// Wraps a panicked or aborted background task.
    fn from(error: tokio::task::JoinError) -> Self {
        EngineError::Task(error.to_string())
    }
}

/// Builds a `map_err` closure that names the failed file action.
pub(super) fn io_error(context: &'static str) -> impl FnOnce(io::Error) -> EngineError {
    move |source| EngineError::Io { context, source }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_transient_errors_are_retryable() {
        assert!(EngineError::HttpStatus(503).is_retryable());
        assert!(EngineError::HttpStatus(429).is_retryable());
        assert!(EngineError::HttpStatus(408).is_retryable());
        assert!(EngineError::ShortBody.is_retryable());
        assert!(!EngineError::HttpStatus(404).is_retryable());
        assert!(!EngineError::RangeIgnored.is_retryable());
        assert!(!EngineError::Cancelled.is_retryable());
        assert!(!EngineError::InvalidRange("x".into()).is_retryable());
    }
}
