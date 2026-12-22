//! Helpers to start and stop the yt-dlp child process.

use std::path::Path;
use std::process::Stdio;

use tokio::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Builds a command for a helper tool. It never opens a console window on
/// Windows, and the process is killed when its handle is dropped, so no tool
/// outlives the app.
pub(super) fn tool_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}
