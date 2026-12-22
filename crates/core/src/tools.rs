//! Locates helper programs such as `yt-dlp` and `ffmpeg`.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

const TOOLS_SUBDIR: &str = "tools";
const EXE_SUFFIX: &str = ".exe";

/// Returns the path of a helper tool such as `yt-dlp` or `ffmpeg`, if found.
///
/// Search order: next to the app, `tools/` next to the app, `extra_dirs`, then `PATH`.
/// Bundled copies win over `PATH`, so the app uses the version it shipped with.
#[must_use]
pub fn locate_tool(name: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let dirs = search_dirs(
        exe_dir.as_deref(),
        extra_dirs,
        env::var_os("PATH").as_deref(),
    );
    find_in_dirs(&executable_name(name), &dirs)
}

/// Builds the ordered folder list. A missing exe folder must not hide `PATH`.
fn search_dirs(
    exe_dir: Option<&Path>,
    extra_dirs: &[PathBuf],
    path_var: Option<&OsStr>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(exe_dir) = exe_dir {
        dirs.push(exe_dir.to_path_buf());
        dirs.push(exe_dir.join(TOOLS_SUBDIR));
    }
    dirs.extend_from_slice(extra_dirs);
    if let Some(path_var) = path_var {
        // An empty `PATH` entry means the current folder, which is unsafe to search.
        dirs.extend(env::split_paths(path_var).filter(|dir| !dir.as_os_str().is_empty()));
    }
    dirs
}

/// Appends `.exe` on Windows when the name has no such suffix.
fn executable_name(name: &str) -> String {
    let has_suffix = name.to_ascii_lowercase().ends_with(EXE_SUFFIX);
    if cfg!(windows) && !has_suffix {
        format!("{name}{EXE_SUFFIX}")
    } else {
        name.to_owned()
    }
}

/// Returns the first existing file named `file_name` in `dirs`.
fn find_in_dirs(file_name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(file_name))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_file_in_first_matching_dir() {
        let dir = env::temp_dir().join(format!("fetchstorm-tools-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(dir.join("sample-tool"), b"").expect("write file");

        let dirs = [dir.join("missing"), dir.clone()];
        assert_eq!(
            find_in_dirs("sample-tool", &dirs),
            Some(dir.join("sample-tool"))
        );
        assert_eq!(find_in_dirs("absent-tool", &dirs), None);

        fs::remove_dir_all(&dir).expect("clean up");
    }

    #[test]
    fn search_order_is_exe_tools_extra_then_path() {
        let path_var = env::join_paths(["/usr/bin", "", "/opt/bin"]).expect("join");
        let dirs = search_dirs(
            Some(Path::new("/app")),
            &[PathBuf::from("/dev/tools")],
            Some(&path_var),
        );
        assert_eq!(
            dirs,
            [
                PathBuf::from("/app"),
                PathBuf::from("/app").join(TOOLS_SUBDIR),
                PathBuf::from("/dev/tools"),
                PathBuf::from("/usr/bin"),
                PathBuf::from("/opt/bin"),
            ]
        );
    }

    #[test]
    fn path_is_still_searched_without_exe_dir() {
        let path_var = env::join_paths(["/usr/bin"]).expect("join");
        let dirs = search_dirs(None, &[], Some(&path_var));
        assert_eq!(dirs, [PathBuf::from("/usr/bin")]);
        assert!(search_dirs(None, &[], None).is_empty());
    }

    #[test]
    fn adds_exe_suffix_only_on_windows_and_only_once() {
        assert_eq!(executable_name("yt-dlp").ends_with(".exe"), cfg!(windows));
        assert_eq!(executable_name("yt-dlp.EXE").matches(".").count(), 1);
    }
}
