//! Core library of `FetchStorm`: the download engines, the SQLite store, the data
//! model and the helpers that the desktop app builds on.

pub mod bandwidth;
pub mod bridge;
pub mod category;
pub mod check;
pub mod checksum;
mod constants;
pub mod engine;
mod job_report;
pub mod model;
pub mod paths;
pub mod pattern;
pub mod remote;
pub mod schedule;
pub mod store;
pub mod tools;
pub mod torrent;
pub mod update;
pub mod video;
