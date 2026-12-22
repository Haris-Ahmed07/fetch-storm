//! Store tests: migrations.

use std::path::Path;

use rusqlite::{params, Connection};

use super::super::migrations::{MIGRATIONS, SCHEMA_VERSION};
use super::super::*;
use crate::engine::Segment;
use crate::model::{AudioChoice, Engine, Priority, VideoOptions};

use super::{sample, subtitled, torrent_row, tracks};

#[test]
fn reopening_a_migrated_database_works() {
    let store = Store::open_in_memory().expect("open");
    store
        .insert(&sample("a.zip", Priority::Normal, 1))
        .expect("insert");

    store.migrate().expect("second migrate");

    assert_eq!(store.list().expect("list").len(), 1);
}

#[test]
fn newer_database_version_is_rejected() {
    let conn = Connection::open_in_memory().expect("open");
    conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .expect("set version");

    assert!(matches!(
        Store::from_connection(conn),
        Err(StoreError::UnsupportedVersion { .. })
    ));
}

#[test]
fn upgrading_a_version_1_database_keeps_its_downloads() {
    let conn = Connection::open_in_memory().expect("open");
    conn.execute_batch(MIGRATIONS[0]).expect("v1 schema");
    conn.pragma_update(None, "user_version", 1)
        .expect("set version");
    conn.execute(
        "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                engine, created_at)
         VALUES ('http://x/a', 'a', '/tmp', 'queued', 'normal', 1, 'http', 5)",
        [],
    )
    .expect("old row");

    let store = Store::from_connection(conn).expect("upgrade");

    assert_eq!(store.list().expect("list").len(), 1);
    store
        .set_default_download_dir(Path::new("/data"))
        .expect("settings table exists");
    let version: i64 = store
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("version");
    assert_eq!(version, SCHEMA_VERSION);
}

#[test]
fn upgrading_a_version_2_database_adds_segments() {
    let conn = Connection::open_in_memory().expect("open");
    conn.execute_batch(MIGRATIONS[0]).expect("v1");
    conn.execute_batch(MIGRATIONS[1]).expect("v2");
    conn.pragma_update(None, "user_version", 2)
        .expect("set version");
    conn.execute(
        "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                engine, created_at)
         VALUES ('http://x/a', 'a', '/tmp', 'paused', 'normal', 1, 'http', 5)",
        [],
    )
    .expect("old row");

    let store = Store::from_connection(conn).expect("upgrade");

    let id = store.list().expect("list")[0].id;
    assert_eq!(
        store.resume_state(id).expect("state"),
        ResumeState::default()
    );
    store
        .save_resume_state(
            id,
            Some("tag"),
            &[Segment {
                start: 0,
                end: None,
                downloaded: 3,
            }],
        )
        .expect("segments table exists");
}

#[test]
fn upgrading_a_version_3_database_adds_video_columns() {
    let conn = Connection::open_in_memory().expect("open");
    for migration in &MIGRATIONS[..3] {
        conn.execute_batch(migration).expect("old schema");
    }
    conn.pragma_update(None, "user_version", 3)
        .expect("set version");
    conn.execute(
        "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                engine, created_at)
         VALUES ('http://x/a', 'a', '/tmp', 'queued', 'normal', 1, 'http', 5)",
        [],
    )
    .expect("old row");

    let store = Store::from_connection(conn).expect("upgrade");

    let rows = store.list().expect("list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].video, None);
    let mut new = sample("v", Priority::Normal, 6);
    new.engine = Engine::Video;
    new.video = Some(VideoOptions::Mp3 { audio_kbps: 128 });
    store.insert(&new).expect("video columns exist");
    let version: i64 = store
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("version");
    assert_eq!(version, SCHEMA_VERSION);
}

#[test]
fn upgrading_a_version_4_database_adds_torrent_columns() {
    let conn = Connection::open_in_memory().expect("open");
    for migration in &MIGRATIONS[..4] {
        conn.execute_batch(migration).expect("old schema");
    }
    conn.pragma_update(None, "user_version", 4)
        .expect("set version");
    conn.execute(
        "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                engine, created_at, video_format, video_audio_kbps)
         VALUES ('http://x/a', 'a', '/tmp', 'queued', 'normal', 1, 'video', 5, 'mp3', 128)",
        [],
    )
    .expect("old row");

    let store = Store::from_connection(conn).expect("upgrade");

    let rows = store.list().expect("list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].video, Some(VideoOptions::Mp3 { audio_kbps: 128 }));
    assert_eq!(rows[0].torrent, None);
    store
        .insert(&torrent_row("t"))
        .expect("torrent columns exist");
    let version: i64 = store
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("version");
    assert_eq!(version, SCHEMA_VERSION);
}

#[test]
fn upgrading_a_version_5_database_adds_the_subtitle_columns() {
    let conn = Connection::open_in_memory().expect("open");
    for migration in &MIGRATIONS[..5] {
        conn.execute_batch(migration).expect("old schema");
    }
    conn.pragma_update(None, "user_version", 5)
        .expect("set version");
    conn.execute(
        "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                engine, created_at, video_format, video_max_height)
         VALUES ('http://x/a', 'a', '/tmp', 'queued', 'normal', 1, 'video', 5, 'mp4', 720)",
        [],
    )
    .expect("old row");

    let store = Store::from_connection(conn).expect("upgrade");

    // An old row has no subtitles, and its other options stay.
    let rows = store.list().expect("list");
    assert_eq!(
        rows[0].video,
        Some(VideoOptions::Mp4 {
            max_height: Some(720),
            subtitles: None,
            audio: AudioChoice::Default,
        })
    );
    let mut new = sample("v", Priority::Normal, 6);
    new.engine = Engine::Video;
    new.video = Some(subtitled(tracks(&[("en", true)], true)));
    store.insert(&new).expect("subtitle columns exist");
    let version: i64 = store
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("version");
    assert_eq!(version, SCHEMA_VERSION);
}

#[test]
fn upgrading_a_version_6_database_adds_the_checksum_columns() {
    let conn = Connection::open_in_memory().expect("open");
    for migration in &MIGRATIONS[..6] {
        conn.execute_batch(migration).expect("old schema");
    }
    conn.pragma_update(None, "user_version", 6)
        .expect("set version");
    conn.execute(
        "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                engine, created_at)
         VALUES ('http://x/a', 'a', '/tmp', 'queued', 'normal', 1, 'http', 5)",
        [],
    )
    .expect("old row");

    let store = Store::from_connection(conn).expect("upgrade");

    let rows = store.list().expect("list");
    assert_eq!(rows[0].checksum, None);
    assert!(!rows[0].checksum_verified);
    assert_eq!(rows.len(), 1);
}

#[test]
fn upgrading_a_version_7_database_fills_the_finish_time_of_completed_rows() {
    let conn = Connection::open_in_memory().expect("open");
    for migration in &MIGRATIONS[..7] {
        conn.execute_batch(migration).expect("old schema");
    }
    conn.pragma_update(None, "user_version", 7)
        .expect("set version");
    for (name, status, created) in [("done", "completed", 500), ("wait", "queued", 600)] {
        conn.execute(
            "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                    engine, created_at)
             VALUES ('http://x/a', ?1, '/tmp', ?2, 'normal', 1, 'http', ?3)",
            params![name, status, created],
        )
        .expect("old row");
    }

    let store = Store::from_connection(conn).expect("upgrade");

    let history = store.history().expect("history");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].download.file_name, "done");
    assert_eq!(history[0].finished_at, 500);
    assert_eq!(SCHEMA_VERSION, 9);
}

#[test]
fn upgrading_a_version_8_database_keeps_the_single_subtitle_language() {
    let conn = Connection::open_in_memory().expect("open");
    for migration in &MIGRATIONS[..8] {
        conn.execute_batch(migration).expect("old schema");
    }
    conn.pragma_update(None, "user_version", 8)
        .expect("set version");
    for (name, lang, auto, embed) in [
        ("manual", Some("en"), Some(0), Some(0)),
        ("auto", Some("pt-BR"), Some(1), Some(1)),
        ("none", None, None, None),
    ] {
        conn.execute(
            "INSERT INTO downloads (url, file_name, save_dir, status, priority, priority_rank,
                                    engine, created_at, video_format, video_max_height,
                                    video_sub_lang, video_sub_auto, video_sub_embed)
             VALUES ('http://x/a', ?1, '/tmp', 'queued', 'normal', 1, 'video', 5, 'mp4', 720,
                     ?2, ?3, ?4)",
            params![name, lang, auto, embed],
        )
        .expect("old row");
    }

    let store = Store::from_connection(conn).expect("upgrade");

    // Old rows have no running time, so they show no duration.
    assert!(store
        .list()
        .expect("list")
        .iter()
        .all(|row| row.active_secs == 0));
    // Each old row keeps its language, its auto flag and its embed flag, with default audio.
    let kept: Vec<_> = store
        .list()
        .expect("list")
        .into_iter()
        .map(|row| row.video)
        .collect();
    let old = |choice| {
        Some(VideoOptions::Mp4 {
            max_height: Some(720),
            subtitles: choice,
            audio: AudioChoice::Default,
        })
    };
    assert_eq!(
        kept,
        [
            old(tracks(&[("en", false)], false)),
            old(tracks(&[("pt-BR", true)], true)),
            old(None),
        ]
    );
}
