//! The system dialog for choosing a .torrent file.

use std::path::PathBuf;

/// Asks the user for a .torrent file with the system dialog. `None` if they cancel.
pub async fn pick_torrent_file() -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_title("Open a .torrent file")
        .add_filter("Torrent files", &["torrent"])
        .pick_file()
        .await
        .map(|file| file.path().to_path_buf())
}
