//! Where the app finds files that ship beside it: the video tools and the browser extension.

use std::path::{Path, PathBuf};

use super::constants::{EXTENSION_FOLDER, FIREFOX_PACKAGE};

/// In debug builds the fetched tools live in the app crate, not next to the exe.
#[cfg(debug_assertions)]
pub fn dev_tool_dirs() -> Vec<PathBuf> {
    let os_dir = if cfg!(windows) { "windows" } else { "linux" };
    vec![Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tools")
        .join(os_dir)]
}

/// Extra folders to search for the video tools. Empty in release builds.
#[cfg(not(debug_assertions))]
pub fn dev_tool_dirs() -> Vec<PathBuf> {
    Vec::new()
}

/// In debug builds the browser extension is the `extension/` folder of the repo.
#[cfg(debug_assertions)]
pub fn extension_dir() -> PathBuf {
    repo_root().join(EXTENSION_FOLDER)
}

/// In release builds the browser extension sits next to the exe.
#[cfg(not(debug_assertions))]
pub fn extension_dir() -> PathBuf {
    exe_dir().join(EXTENSION_FOLDER)
}

/// The signed Firefox package. The repo's `scripts/build-xpi.sh` writes it to `dist/`.
#[cfg(debug_assertions)]
pub fn extension_xpi_path() -> PathBuf {
    repo_root().join("dist").join(FIREFOX_PACKAGE)
}

/// The path of the Firefox package.
#[cfg(not(debug_assertions))]
pub fn extension_xpi_path() -> PathBuf {
    exe_dir().join(FIREFOX_PACKAGE)
}

/// The workspace root: two folders above this crate (`crates/app`).
#[cfg(debug_assertions)]
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// The folder of the running executable.
#[cfg(not(debug_assertions))]
fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}
