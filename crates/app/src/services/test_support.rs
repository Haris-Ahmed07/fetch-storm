//! Shared helpers for the tests of the `services` submodules.

use std::path::{Path, PathBuf};
use std::time::Duration;

use fetchstorm_core::model::{
    AudioChoice, Download, Engine as EngineKind, NewDownload, Priority, Status, VideoOptions,
};
use fetchstorm_core::store::Store;
use fetchstorm_core::torrent::{self, TorrentMeta};

use super::{Services, TorrentRequest, VideoRequest};

pub(super) fn services_with(store: Store) -> Services {
    // The session folder is only created when a torrent runs, and no test runs one.
    let session_dir = std::env::temp_dir().join("fetchstorm-services-test-session");
    Services::from_store(store, session_dir).expect("services")
}

pub(super) fn insert_row(store: &Store, dir: &Path, name: &str) -> Download {
    let id = store
        .insert(&NewDownload {
            url: "http://example.com/a".to_owned(),
            file_name: name.to_owned(),
            save_dir: dir.to_path_buf(),
            total_bytes: Some(10),
            priority: Priority::Normal,
            engine: EngineKind::Http,
            video: None,
            torrent: None,
            created_at: 1,
            checksum: None,
        })
        .expect("insert");
    store
        .list()
        .expect("list")
        .into_iter()
        .find(|d| d.id == id)
        .expect("row")
}

pub(super) fn queued_row(store: &Store, name: &str, priority: Priority, created_at: i64) -> i64 {
    store
        .insert(&NewDownload {
            url: format!("http://example.com/{name}"),
            file_name: name.to_owned(),
            save_dir: PathBuf::from("/tmp"),
            total_bytes: Some(10),
            priority,
            engine: EngineKind::Http,
            video: None,
            torrent: None,
            created_at,
            checksum: None,
        })
        .expect("insert")
}

/// A web server on a thread that sends a huge body slowly, so a download stays running.
pub(super) fn slow_server() -> String {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    const BODY_BYTES: u64 = 1_000_000_000;
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut reader = BufReader::new(&stream);
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    return;
                }
                let mut header = String::new();
                while reader.read_line(&mut header).is_ok_and(|n| n > 2) {
                    header.clear();
                }
                let mut out = &stream;
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {BODY_BYTES}\r\n\r\n");
                if out.write_all(head.as_bytes()).is_err() || request_line.starts_with("HEAD") {
                    return;
                }
                let chunk = [7u8; 8192];
                // The loop ends when the client closes the connection.
                while out.write_all(&chunk).is_ok() {
                    std::thread::sleep(Duration::from_millis(10));
                }
            });
        }
    });
    format!("http://{address}")
}

pub(super) async fn add_slow(services: &Services, base: &str, name: &str, dir: &Path) -> i64 {
    services
        .add(&format!("{base}/{name}"), dir, None)
        .await
        .expect("add");
    services
        .list()
        .expect("list")
        .into_iter()
        .find(|d| d.file_name == name)
        .expect("row")
        .id
}

pub(super) fn status_of(services: &Services, id: i64) -> Status {
    services
        .list()
        .expect("list")
        .into_iter()
        .find(|d| d.id == id)
        .expect("row")
        .status
}

pub(super) fn torrent_request(files: Vec<usize>) -> TorrentRequest {
    let file = |index: usize, size: u64| torrent::TorrentFile {
        index,
        path: format!("f{index}"),
        size,
    };
    TorrentRequest {
        source: "magnet:?xt=urn:btih:abc".to_owned(),
        meta: TorrentMeta {
            info_hash: "ab".repeat(20),
            name: "pack".to_owned(),
            total_bytes: 15,
            files: vec![file(0, 5), file(1, 10)],
            bytes: vec![1, 2, 3],
        },
        files,
    }
}

pub(super) fn video_request(options: VideoOptions) -> VideoRequest {
    VideoRequest {
        url: "https://youtu.be/abc".to_owned(),
        title: "Clip".to_owned(),
        size: None,
        options,
    }
}

pub(super) fn mp4_options() -> VideoOptions {
    VideoOptions::Mp4 {
        max_height: None,
        subtitles: None,
        audio: AudioChoice::Default,
    }
}
