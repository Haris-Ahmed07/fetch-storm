//! Cancel, progress events and the store updates of background jobs.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::Url;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::server::*;
use crate::engine::*;
use crate::model::{Engine as EngineKind, NewDownload, Priority, Status};
use crate::store::Store;

/// Serves part of a body, then stalls, so a download can be cancelled mid-way.
async fn start_stalling_server(total: usize, sent: usize) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                stall_after_partial_body(&mut socket, total, sent).await;
            });
        }
    });
    addr
}

async fn stall_after_partial_body(socket: &mut TcpStream, total: usize, sent: usize) {
    let mut buffer = [0u8; 1024];
    let _ = socket.read(&mut buffer).await;
    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n\r\n");
    let _ = socket.write_all(head.as_bytes()).await;
    let _ = socket.write_all(&vec![7u8; sent]).await;
    tokio::time::sleep(Duration::from_secs(60)).await;
}

#[tokio::test]
async fn cancel_stops_the_download_and_keeps_the_part_file() {
    let total = 1_000_000;
    let sent = 5_000;
    let addr = start_stalling_server(total, sent).await;
    let dir = tempfile::tempdir().expect("temp dir");
    let final_path = dir.path().join("big.bin");
    let plan = DownloadPlan {
        url: Url::parse(&format!("http://{addr}/big.bin")).expect("url"),
        part_path: part_path(&final_path),
        final_path: final_path.clone(),
        total_bytes: Some(total as u64),
        segments: plan_segments(Some(total as u64), false, 1),
        validator: None,
        checksum: None,
    };
    let engine = Engine::new().expect("engine");
    let (events, mut received) = mpsc::channel(64);
    let cancel = CancellationToken::new();
    let task = tokio::spawn({
        let cancel = cancel.clone();
        let plan = plan.clone();
        async move { engine.download(plan, events, cancel).await }
    });

    // Wait until bytes arrived, so the cancel hits a running transfer.
    loop {
        let event = received.recv().await.expect("progress event");
        if event.downloaded_bytes >= sent as u64 {
            break;
        }
    }
    cancel.cancel();
    let result = tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .expect("download stops after cancel")
        .expect("task joins");

    assert!(matches!(result, Err(EngineError::Cancelled)));
    assert!(plan.part_path.exists());
    assert!(!final_path.exists());
}

#[tokio::test]
async fn progress_events_report_totals() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url("/file")).await.expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    let (events, mut received) = mpsc::channel(64);

    engine
        .download(plan, events, CancellationToken::new())
        .await
        .expect("download");

    let mut last = None;
    while let Ok(event) = received.try_recv() {
        last = Some(event);
    }
    let last = last.expect("at least the final event");
    assert_eq!(last.downloaded_bytes, server.data.len() as u64);
    assert_eq!(last.total_bytes, Some(server.data.len() as u64));
    assert_eq!(last.segments.len(), 4);
}

#[tokio::test]
async fn job_records_completion_in_the_store() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine.probe(&server.url("/file")).await.expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    let store: SharedStore = Arc::new(Mutex::new(Store::open_in_memory().expect("store")));
    let id = store
        .lock()
        .expect("lock")
        .insert(&NewDownload {
            url: server.url("/file"),
            file_name: plan.file_name(),
            save_dir: dir.path().to_path_buf(),
            total_bytes: plan.total_bytes,
            priority: Priority::Normal,
            engine: EngineKind::Http,
            video: None,
            torrent: None,
            created_at: 1,
            checksum: None,
        })
        .expect("insert");

    let mut job = spawn_job(
        &Handle::current(),
        &engine,
        Arc::clone(&store),
        id,
        plan,
        CancellationToken::new(),
        crate::bandwidth::Throttle::unlimited(),
    )
    .await
    .expect("spawn job");
    while job.events.recv().await.is_some() {}
    job.task.await.expect("job task");

    let rows = store.lock().expect("lock").list().expect("list");
    assert_eq!(rows[0].status, Status::Completed);
    assert_eq!(rows[0].downloaded_bytes, server.data.len() as u64);
}

#[tokio::test]
async fn job_records_failure_text() {
    let server = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(4);
    let probe = engine
        .probe(&server.url("/wrongrange"))
        .await
        .expect("probe");
    let plan = engine.prepare(&probe, dir.path()).expect("prepare");
    let store: SharedStore = Arc::new(Mutex::new(Store::open_in_memory().expect("store")));
    let id = store
        .lock()
        .expect("lock")
        .insert(&NewDownload {
            url: server.url("/wrongrange"),
            file_name: plan.file_name(),
            save_dir: dir.path().to_path_buf(),
            total_bytes: plan.total_bytes,
            priority: Priority::Normal,
            engine: EngineKind::Http,
            video: None,
            torrent: None,
            created_at: 1,
            checksum: None,
        })
        .expect("insert");

    let mut job = spawn_job(
        &Handle::current(),
        &engine,
        Arc::clone(&store),
        id,
        plan,
        CancellationToken::new(),
        crate::bandwidth::Throttle::unlimited(),
    )
    .await
    .expect("spawn job");
    while job.events.recv().await.is_some() {}
    job.task.await.expect("job task");

    let rows = store.lock().expect("lock").list().expect("list");
    assert_eq!(rows[0].status, Status::Failed);
    assert!(rows[0]
        .error
        .as_deref()
        .is_some_and(|e| e.contains("range")));
}
