//! Torrent downloads through librqbit, run as a library.
//!
//! `TorrentEngine` owns the one session of the app. `parse_magnet` and
//! `parse_torrent_bytes` read links and files. `spawn_torrent_job` downloads one
//! torrent with the same store updates and progress events as the HTTP engine.

mod constants;
mod engine;
mod job;
mod meta;
mod progress;
mod selection;
mod start;
mod types;

#[cfg(test)]
mod tests;

pub use constants::METADATA_TIMEOUT;
pub use job::spawn_torrent_job;
pub use meta::{parse_magnet, parse_torrent_bytes};
pub use selection::{decode_indexes, encode_indexes, selected_indexes};
pub use types::{MagnetInfo, TorrentEngine, TorrentFile, TorrentJobSpec, TorrentMeta};
