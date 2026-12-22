//! Platform folders for app data and downloads, and a check that a folder is writable.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use directories::{ProjectDirs, UserDirs};
use thiserror::Error;

const QUALIFIER: &str = "com";
const ORGANIZATION: &str = "Haris-Ahmed07";
const APPLICATION: &str = "fetchstorm";
const TORRENT_SESSION_DIR: &str = "torrent-session";
const WRITE_TEST_FILE: &str = ".fetchstorm-write-test";

/// Returns the folder for the database and settings.
///
/// The folder is machine-local, so Windows does not roam it. Returns `None` when
/// the OS reports no home folder.
#[must_use]
pub fn app_data_dir() -> Option<PathBuf> {
    ProjectDirs::from(QUALIFIER, ORGANIZATION, APPLICATION)
        .map(|dirs| dirs.data_local_dir().to_path_buf())
}

/// Returns the folder that holds the torrent session: resume data and the peer list.
///
/// Torrents continue after a restart because of what is saved here.
#[must_use]
pub fn torrent_session_dir() -> Option<PathBuf> {
    app_data_dir().map(|dir| dir.join(TORRENT_SESSION_DIR))
}

/// Returns the default save folder: the user's Downloads folder, else the home folder.
pub fn default_download_dir() -> Option<PathBuf> {
    let user = UserDirs::new()?;
    Some(
        user.download_dir()
            .map_or_else(|| user.home_dir().to_path_buf(), PathBuf::from),
    )
}

/// Returns the saved download folder if it still exists, else [`default_download_dir`].
#[must_use]
pub fn effective_download_dir(saved: Option<PathBuf>) -> Option<PathBuf> {
    pick_download_dir(saved, default_download_dir())
}

/// Returns `saved` if it is an existing folder, else `fallback`.
fn pick_download_dir(saved: Option<PathBuf>, fallback: Option<PathBuf>) -> Option<PathBuf> {
    saved.filter(|dir| dir.is_dir()).or(fallback)
}

/// Why a folder cannot be used for downloads.
#[derive(Debug, Error)]
pub enum FolderError {
    /// The path exists but is not a folder.
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
    /// The folder is missing and could not be created.
    #[error("cannot create the folder {path}: {source}")]
    Create { path: PathBuf, source: io::Error },
    /// The folder exists but a test file could not be written to it.
    #[error("cannot write to the folder {path}: {source}")]
    NotWritable { path: PathBuf, source: io::Error },
}

/// Creates the folder if needed and proves that files can be written to it.
///
/// # Errors
///
/// Returns [`FolderError`] when the path is a file, the folder cannot be created,
/// or a probe file cannot be written.
pub fn ensure_writable_dir(dir: &Path) -> Result<(), FolderError> {
    if dir.exists() && !dir.is_dir() {
        return Err(FolderError::NotAFolder(dir.to_path_buf()));
    }
    fs::create_dir_all(dir).map_err(|source| FolderError::Create {
        path: dir.to_path_buf(),
        source,
    })?;
    let probe = dir.join(WRITE_TEST_FILE);
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
        .map_err(|source| FolderError::NotWritable {
            path: dir.to_path_buf(),
            source,
        })?;
    // A leftover empty probe file is harmless, so a failed cleanup is not an error.
    drop(fs::remove_file(&probe));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_torrent_session_lives_inside_the_app_data_folder() {
        let (Some(app), Some(session)) = (app_data_dir(), torrent_session_dir()) else {
            return;
        };
        assert_eq!(session.parent(), Some(app.as_path()));
    }

    #[test]
    fn saved_folder_wins_when_it_exists() {
        let dir = tempfile::tempdir().expect("temp dir");
        let picked = pick_download_dir(Some(dir.path().to_path_buf()), Some(PathBuf::from("/fb")));
        assert_eq!(picked, Some(dir.path().to_path_buf()));
    }

    #[test]
    fn fallback_is_used_when_unset_or_missing() {
        let fallback = Some(PathBuf::from("/fb"));
        assert_eq!(pick_download_dir(None, fallback.clone()), fallback);
        let missing = Some(PathBuf::from("/definitely/not/here/fetchstorm"));
        assert_eq!(pick_download_dir(missing, fallback.clone()), fallback);
    }

    #[test]
    fn missing_folders_are_created() {
        let dir = tempfile::tempdir().expect("temp dir");
        let nested = dir.path().join("a").join("b");

        ensure_writable_dir(&nested).expect("create and write");

        assert!(nested.is_dir());
        assert!(!nested.join(WRITE_TEST_FILE).exists());
    }

    #[test]
    fn a_file_is_not_a_folder() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("f");
        fs::write(&file, b"x").expect("write");

        assert!(matches!(
            ensure_writable_dir(&file),
            Err(FolderError::NotAFolder(_))
        ));
        assert!(matches!(
            ensure_writable_dir(&file.join("sub")),
            Err(FolderError::Create { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_is_rejected() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().expect("temp dir");
        let locked = dir.path().join("locked");
        fs::create_dir(&locked).expect("create");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).expect("chmod");

        let result = ensure_writable_dir(&locked);

        // Root can write anywhere, so the check only applies to normal users.
        if fs::write(locked.join("probe"), b"x").is_err() {
            assert!(matches!(result, Err(FolderError::NotWritable { .. })));
        }
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).expect("restore");
    }
}
