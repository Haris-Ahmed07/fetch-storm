//! Shows a download in the system file manager.

use std::path::Path;
use std::process::Command;
#[cfg(not(windows))]
use std::process::Stdio;

/// Opens the file manager at `file`, with the file selected when it exists.
/// An unfinished download has no final file yet, so its folder opens instead.
pub fn show_in_folder(file: &Path, folder: &Path) -> Result<(), String> {
    if !folder.is_dir() {
        return Err(format!("The folder {} does not exist", folder.display()));
    }
    let opened = if file.is_file() {
        select_file(file)
    } else {
        open_folder(folder)
    };
    if opened {
        Ok(())
    } else {
        Err("Cannot open the file manager".to_owned())
    }
}

/// Runs a command with no output and reports whether it succeeded.
#[cfg(not(windows))]
fn run(command: &mut Command) -> bool {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Shows the file selected in the file manager.
#[cfg(windows)]
fn select_file(file: &Path) -> bool {
    // Explorer returns exit code 1 even on success, so only a spawn failure counts.
    let mut select = std::ffi::OsString::from("/select,");
    select.push(file);
    Command::new("explorer").arg(select).spawn().is_ok()
}

/// Opens the folder in the file manager.
#[cfg(windows)]
fn open_folder(folder: &Path) -> bool {
    Command::new("explorer").arg(folder).spawn().is_ok()
}

/// Shows the file selected in the file manager.
#[cfg(not(windows))]
fn select_file(file: &Path) -> bool {
    // The FileManager1 D-Bus call selects the file in Nautilus, Dolphin, Nemo and others.
    let shown = run(Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.FileManager1",
            "--type=method_call",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("array:string:{}", file_uri(file)))
        .arg("string:"));
    shown || file.parent().is_some_and(open_folder)
}

/// Opens the folder in the file manager.
#[cfg(not(windows))]
fn open_folder(folder: &Path) -> bool {
    run(Command::new("xdg-open").arg(folder))
}

/// Percent-encodes every byte outside the URI unreserved set, keeping the slashes.
#[cfg(not(windows))]
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn file_uri_encodes_spaces_commas_and_unicode() {
        let uri = file_uri(Path::new("/home/a b/x,y é.mp4"));
        assert_eq!(uri, "file:///home/a%20b/x%2Cy%20%C3%A9.mp4");
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let result = show_in_folder(Path::new("/no/such/file"), Path::new("/no/such"));
        assert!(result.is_err());
    }
}
