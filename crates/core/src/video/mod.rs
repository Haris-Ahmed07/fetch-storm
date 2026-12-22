//! Video downloads through yt-dlp, run as a child process.
//!
//! `detect_engine` guesses the engine of a link. `fetch_info` reads the video
//! details. `spawn_video_job` downloads one video with the same store updates and
//! progress events as the HTTP engine.

mod args;
mod constants;
mod detect;
mod info;
mod job;
mod language;
mod parse;
mod process;
mod progress;
mod quality;
mod retag;
mod run;
mod tools;
mod tracks;
mod types;

pub use args::build_args;
pub use constants::{AUDIO_BITRATES, DEFAULT_AUDIO_KBPS};
pub use detect::detect_engine;
pub use info::fetch_info;
pub use job::{planned_name, spawn_video_job};
pub use language::language_name;
pub use parse::parse_info;
pub use progress::parse_progress;
pub use quality::{default_height, playlist_qualities};
pub use tools::{locate_ffmpeg, locate_video_tools, locate_yt_dlp};
pub use types::{
    MediaInfo, PlaylistEntry, Quality, SubtitleLang, VideoArgs, VideoJobSpec, VideoTools,
};

#[cfg(test)]
mod tests;

#[cfg(all(test, unix))]
mod job_tests;

#[cfg(all(test, unix))]
mod test_support {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    const READY_FLAG: &str = "--probe-ready";
    const READY_TRIES: usize = 100;

    /// Writes an executable shell script that stands in for yt-dlp.
    ///
    /// Another test thread can fork while the file is open for writing, and that
    /// child keeps the file busy until it runs its own program. Running the script
    /// until Linux stops answering "text file busy" avoids a flaky first start.
    pub fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        let script = format!("#!/bin/sh\n[ \"$1\" = \"{READY_FLAG}\" ] && exit 0\n{body}\n");
        std::fs::write(&path, script).expect("write script");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("make script executable");
        for _ in 0..READY_TRIES {
            let started = Command::new(&path)
                .arg(READY_FLAG)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if started.is_ok() {
                return path;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the script {} never became ready", path.display());
    }
}
