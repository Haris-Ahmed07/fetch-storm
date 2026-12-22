//! Two downloads from one local server share a bandwidth cap.
//! The allocator must give the high priority download most of the bandwidth.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::State;
use axum::http::header::{ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, RANGE};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::Response;
use axum::routing::any;
use axum::Router;
use fetchstorm_core::bandwidth::{Allocator, Throttle};
use fetchstorm_core::engine::Engine;
use fetchstorm_core::model::Priority;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Mutex};
use tokio_util::sync::CancellationToken;

/// The size the server claims. The body is never stored, so this costs no memory.
const FILE_BYTES: u64 = 1024 * 1024 * 1024;
/// Size of each body chunk the server sends.
const CHUNK: usize = 16 * 1024;
/// Capacity of the whole server, shared by every connection.
const SERVER_BYTES_PER_SEC: u64 = 24 * 1024 * 1024;
/// Both sides of the flip must show at least this ratio.
const MIN_RATIO: f64 = 2.5;
/// Time the allocator needs to learn the capacity before the first measurement.
const WARM_UP: Duration = Duration::from_secs(4);
/// Length of one measurement.
const WINDOW: Duration = Duration::from_secs(4);
/// Time the new priorities need to show in the measured speeds.
const SETTLE_AFTER_SWITCH: Duration = Duration::from_secs(6);

/// Hands out the shared capacity in the order the connections ask for it.
struct Pacer {
    next_free: Mutex<Instant>,
}

impl Pacer {
    /// Waits until `bytes` fit into the shared capacity.
    async fn take(&self, bytes: usize) {
        let start = {
            let mut next = self.next_free.lock().await;
            let start = (*next).max(Instant::now());
            *next = start + Duration::from_secs_f64(bytes as f64 / SERVER_BYTES_PER_SEC as f64);
            start
        };
        tokio::time::sleep_until(start.into()).await;
    }
}

/// Serves a 1 GiB file of filler bytes, with range support, paced by the shared capacity.
async fn serve(State(pacer): State<Arc<Pacer>>, method: Method, headers: HeaderMap) -> Response {
    let range = headers
        .get(RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.strip_prefix("bytes="))
        .and_then(|text| text.split_once('-'))
        .and_then(|(from, to)| Some((from.parse::<u64>().ok()?, to.parse::<u64>().ok()?)));
    let (from, to) = range.unwrap_or((0, FILE_BYTES - 1));
    let length = to - from + 1;
    let builder = Response::builder()
        .header(ACCEPT_RANGES, "bytes")
        .header(CONTENT_LENGTH, length);
    let builder = match range {
        Some(_) => builder
            .status(StatusCode::PARTIAL_CONTENT)
            .header(CONTENT_RANGE, format!("bytes {from}-{to}/{FILE_BYTES}")),
        None => builder,
    };
    if method == Method::HEAD {
        return builder
            .header(CONTENT_LENGTH, FILE_BYTES)
            .body(Body::empty())
            .expect("response");
    }
    let stream = futures_util::stream::unfold(length, move |left| {
        let pacer = Arc::clone(&pacer);
        async move {
            if left == 0 {
                return None;
            }
            let size = (left as usize).min(CHUNK);
            pacer.take(size).await;
            let chunk = Ok::<_, std::io::Error>(vec![7u8; size]);
            Some((chunk, left - size as u64))
        }
    });
    builder.body(Body::from_stream(stream)).expect("response")
}

/// Starts the server and returns the file URL.
async fn start_server() -> String {
    let pacer = Arc::new(Pacer {
        next_free: Mutex::new(Instant::now()),
    });
    let app = Router::new().route("/file", any(serve)).with_state(pacer);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = listener.local_addr().expect("address");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve");
    });
    format!("http://{address}/file")
}

/// A download in progress and the handles to measure and stop it.
struct Running {
    throttle: Arc<Throttle>,
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
}

/// Probes `url`, registers the job with the allocator and starts a paced download.
async fn start_download(
    engine: &Engine,
    allocator: &Allocator,
    id: i64,
    priority: Priority,
    url: &str,
    dir: &std::path::Path,
) -> Running {
    let probe = engine.probe(url).await.expect("probe");
    // Each job gets its own file name, so the two never share a part file.
    let probe = fetchstorm_core::engine::Probe {
        file_name: format!("file-{id}.bin"),
        ..probe
    };
    let engine_for_plan = engine.clone();
    let save_dir = dir.to_path_buf();
    let plan = tokio::task::spawn_blocking(move || engine_for_plan.prepare(&probe, &save_dir))
        .await
        .expect("join")
        .expect("plan");
    let throttle = allocator.register(id, priority);
    let cancel = CancellationToken::new();
    let (events, mut sink) = mpsc::channel(64);
    tokio::spawn(async move { while sink.recv().await.is_some() {} });
    let task = {
        let (engine, throttle, cancel) = (engine.clone(), Arc::clone(&throttle), cancel.clone());
        tokio::spawn(async move {
            // The test ends by cancelling, so the result is not interesting.
            drop(engine.download_paced(plan, events, cancel, throttle).await);
        })
    };
    Running {
        throttle,
        cancel,
        task,
    }
}

/// Measures the bytes per second of both jobs over one window.
async fn measure(first: &Running, second: &Running) -> (f64, f64) {
    let before = (first.throttle.bytes(), second.throttle.bytes());
    let started = Instant::now();
    tokio::time::sleep(WINDOW).await;
    let seconds = started.elapsed().as_secs_f64();
    (
        (first.throttle.bytes() - before.0) as f64 / seconds,
        (second.throttle.bytes() - before.1) as f64 / seconds,
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
// Windows CI runners cannot keep a steady loopback rate, so this timing test is Unix only.
#[cfg_attr(windows, ignore)]
async fn the_high_priority_download_gets_most_of_a_shared_site_and_a_switch_flips_it() {
    let url = start_server().await;
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = Engine::new().expect("engine").with_segment_count(2);
    let allocator = Allocator::new();
    let ticker = allocator.spawn(&tokio::runtime::Handle::current());

    let first = start_download(&engine, &allocator, 1, Priority::High, &url, dir.path()).await;
    let second = start_download(&engine, &allocator, 2, Priority::Low, &url, dir.path()).await;
    tokio::time::sleep(WARM_UP).await;
    let (high, low) = measure(&first, &second).await;
    eprintln!("High {:.2} MB/s, Low {:.2} MB/s", high / 1e6, low / 1e6);
    assert!(high >= MIN_RATIO * low, "high {high} low {low}");
    let total = high + low;
    assert!(
        total >= 0.8 * SERVER_BYTES_PER_SEC as f64,
        "the total fell to {total}"
    );

    allocator.set_priority(1, Priority::Low);
    allocator.set_priority(2, Priority::High);
    // The caps move at once. The bytes follow when the socket buffers of the job that
    // just lost its priority are full again, which on loopback takes a few seconds.
    assert!(first.throttle.cap().is_some());
    assert_eq!(second.throttle.cap(), None);
    tokio::time::sleep(SETTLE_AFTER_SWITCH).await;
    let (now_low, now_high) = measure(&first, &second).await;
    eprintln!(
        "after the switch: High {:.2} MB/s, Low {:.2} MB/s",
        now_high / 1e6,
        now_low / 1e6
    );
    assert!(
        now_high >= MIN_RATIO * now_low,
        "high {now_high} low {now_low}"
    );

    for job in [first, second] {
        job.cancel.cancel();
        job.task.await.expect("task");
    }
    ticker.abort();
}
