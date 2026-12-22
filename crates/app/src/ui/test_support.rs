//! Fixtures shared by the UI tests.

use std::path::PathBuf;

use fetchstorm_core::model::{Download, Engine, Priority, Status};

/// A queued-style HTTP download with the given status and plain defaults.
pub fn sample_download(status: Status) -> Download {
    Download {
        id: 1,
        url: "https://example.com/a.zip".to_owned(),
        file_name: "a.zip".to_owned(),
        save_dir: PathBuf::from("/tmp"),
        total_bytes: Some(100),
        downloaded_bytes: 0,
        status,
        priority: Priority::Normal,
        engine: Engine::Http,
        video: None,
        torrent: None,
        created_at: 0,
        checksum: None,
        checksum_verified: false,
        active_secs: 0,
        error: None,
    }
}
