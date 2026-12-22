//! Shared helpers for the store tests.

mod connection;
mod downloads;
mod history;
mod migrations;
mod resume;
mod settings;
mod torrent;
mod video;

use std::path::PathBuf;

use crate::model::{
    AudioChoice, Engine, NewDownload, NewTorrent, Priority, SubtitleChoice, SubtitleTrack,
    VideoOptions,
};

/// Builds a plain HTTP download with the given name, priority and creation time.
fn sample(name: &str, priority: Priority, created_at: i64) -> NewDownload {
    NewDownload {
        url: format!("https://example.com/{name}"),
        file_name: name.to_owned(),
        save_dir: PathBuf::from("/tmp/downloads"),
        total_bytes: Some(1000),
        priority,
        engine: Engine::Http,
        video: None,
        torrent: None,
        created_at,
        checksum: None,
    }
}

/// Builds a torrent download row with fixed info hash, file list and bytes.
fn torrent_row(name: &str) -> NewDownload {
    let mut new = sample(name, Priority::Normal, 1);
    new.url = "magnet:?xt=urn:btih:abc".to_owned();
    new.engine = Engine::Torrent;
    new.torrent = Some(NewTorrent {
        info_hash: "abc123".to_owned(),
        files: vec![0, 2, 5],
        bytes: vec![0, 1, 2, 255],
    });
    new
}

/// Builds MP4 video options capped at 1080p with the given subtitle choice.
fn subtitled(choice: Option<SubtitleChoice>) -> VideoOptions {
    VideoOptions::Mp4 {
        max_height: Some(1080),
        subtitles: choice,
        audio: AudioChoice::Default,
    }
}

/// Builds a subtitle choice from `(code, auto)` pairs.
fn tracks(pairs: &[(&str, bool)], embed: bool) -> Option<SubtitleChoice> {
    let tracks = pairs
        .iter()
        .map(|&(lang, auto)| SubtitleTrack::new(lang, auto))
        .collect::<Option<Vec<_>>>()?;
    SubtitleChoice::new(tracks, embed)
}
