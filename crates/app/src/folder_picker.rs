//! The system dialog for choosing a folder.

use std::path::{Path, PathBuf};

/// Asks the user for a folder with the system dialog. `None` if they cancel.
pub async fn pick_folder(start: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Choose a download folder");
    if let Some(start) = start {
        dialog = dialog.set_directory(start);
    }
    dialog
        .pick_folder()
        .await
        .map(|folder| folder.path().to_path_buf())
}
