//! Final and `.part` paths: numbered names and atomic reservation of an unused one.

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};

use super::constants::{MAX_UNIQUE_TRIES, PART_SUFFIX};
use super::error::{io_error, EngineError};
use super::filename::split_extension;

/// Returns `<final path>.part`, where the data goes until the download is complete.
#[must_use]
pub fn part_path(final_path: &Path) -> PathBuf {
    let mut name = final_path.as_os_str().to_owned();
    name.push(PART_SUFFIX);
    PathBuf::from(name)
}

/// Returns the path for numbered attempt `attempt`, where attempt 0 is the plain name.
fn candidate_path(dir: &Path, name: &str, attempt: u32) -> PathBuf {
    if attempt == 0 {
        return dir.join(name);
    }
    let (stem, extension) = split_extension(name);
    dir.join(format!("{stem} ({attempt}){extension}"))
}

/// Returns `dir/name`, or `dir/name (1).ext`, `name (2).ext` and so on until unused.
///
/// # Errors
///
/// Returns [`EngineError::NoFreeName`] when every numbered name is taken.
pub(super) fn unique_path(dir: &Path, name: &str) -> Result<PathBuf, EngineError> {
    (0..=MAX_UNIQUE_TRIES)
        .map(|attempt| candidate_path(dir, name, attempt))
        .find(|candidate| !is_taken(candidate))
        .ok_or_else(|| EngineError::NoFreeName(name.to_owned()))
}

/// Returns the last component of `path` as text, or `None` when the path has none.
///
/// Invalid UTF-8 is replaced, so the result is only fit for display and names.
pub(crate) fn file_name_lossy(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// Returns a free sibling of `final_path`, used when the wanted name got taken during a download.
///
/// # Errors
///
/// Returns [`EngineError::NoFreeName`] when every numbered name is taken.
pub(super) fn next_free_path(final_path: &Path) -> Result<PathBuf, EngineError> {
    let dir = final_path.parent().unwrap_or_else(|| Path::new("."));
    let name = file_name_lossy(final_path).unwrap_or_default();
    unique_path(dir, &name)
}

/// Like [`unique_path`], but also creates the empty `.part` file. `create_new` is atomic,
/// so two downloads started at the same time can never pick the same name.
///
/// # Errors
///
/// Returns an error when no name is free or the file system refuses the reservation.
pub(super) fn reserve_path(dir: &Path, name: &str) -> Result<PathBuf, EngineError> {
    for attempt in 0..=MAX_UNIQUE_TRIES {
        let candidate = candidate_path(dir, name, attempt);
        if candidate.exists() {
            continue;
        }
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part_path(&candidate))
        {
            Ok(_) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(io_error("reserve the file name")(error)),
        }
    }
    Err(EngineError::NoFreeName(name.to_owned()))
}

/// Returns `true` when the name, or its `.part` file, already exists.
fn is_taken(path: &Path) -> bool {
    // A leftover .part file also blocks the name, so two downloads never share it.
    path.exists() || part_path(path).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_path_adds_a_counter() {
        let dir = tempfile::tempdir().expect("temp dir");
        let first = unique_path(dir.path(), "song.mp3").expect("free name");
        assert_eq!(first, dir.path().join("song.mp3"));

        std::fs::write(&first, b"x").expect("write");
        let second = unique_path(dir.path(), "song.mp3").expect("free name");
        assert_eq!(second, dir.path().join("song (1).mp3"));

        std::fs::write(part_path(&second), b"x").expect("write part");
        let third = unique_path(dir.path(), "song.mp3").expect("free name");
        assert_eq!(third, dir.path().join("song (2).mp3"));
    }

    #[test]
    fn unique_path_handles_names_without_extension() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("README"), b"x").expect("write");
        let next = unique_path(dir.path(), "README").expect("free name");
        assert_eq!(next, dir.path().join("README (1)"));
    }

    #[test]
    fn reserving_a_name_creates_the_part_file_and_blocks_reuse() {
        let dir = tempfile::tempdir().expect("temp dir");

        let first = reserve_path(dir.path(), "a.zip").expect("reserve");
        let second = reserve_path(dir.path(), "a.zip").expect("reserve");

        assert_eq!(first, dir.path().join("a.zip"));
        assert_eq!(second, dir.path().join("a (1).zip"));
        assert!(part_path(&first).exists());
        assert!(part_path(&second).exists());
    }

    #[test]
    fn part_path_appends_suffix() {
        assert_eq!(
            part_path(Path::new("/d/a.zip")),
            PathBuf::from("/d/a.zip.part")
        );
    }
}
