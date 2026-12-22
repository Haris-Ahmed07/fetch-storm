//! Fixtures for the History tests.

use std::path::PathBuf;

use chrono::{Local, NaiveDate, TimeZone};
use fetchstorm_core::model::{Download, Engine, HistoryEntry, Priority, Status};

pub(super) fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).expect("date")
}

/// Noon of a local day, so a daylight saving shift cannot move it to another day.
pub(super) fn noon(day: NaiveDate) -> i64 {
    Local
        .from_local_datetime(&day.and_hms_opt(12, 0, 0).expect("time"))
        .single()
        .expect("local time")
        .timestamp()
}

pub(super) fn entry(name: &str, size: u64, day: NaiveDate) -> HistoryEntry {
    HistoryEntry {
        download: Download {
            id: 1,
            url: format!("https://example.com/files/{name}"),
            file_name: name.to_owned(),
            save_dir: PathBuf::from("/tmp"),
            total_bytes: Some(size),
            downloaded_bytes: size,
            status: Status::Completed,
            priority: Priority::Normal,
            engine: Engine::Http,
            video: None,
            torrent: None,
            created_at: 0,
            error: None,
            checksum: None,
            checksum_verified: false,
            active_secs: 0,
        },
        finished_at: noon(day),
    }
}
