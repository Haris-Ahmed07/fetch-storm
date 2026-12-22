//! End-to-end tests of the torrent job against a seeder on localhost.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use librqbit::spawn_utils::BlockingSpawner;
use librqbit::{
    create_torrent, AddTorrent, AddTorrentOptions, CreateTorrentOptions, Session, SessionOptions,
    TorrentStatsState,
};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use super::engine::make_local_only;
use super::job::spawn_torrent_job;
use super::meta::parse_torrent_bytes;
use super::types::{TorrentEngine, TorrentJobSpec};
use crate::bandwidth::Throttle;
use crate::engine::{lock_store, EngineError, ProgressEvent, RunningJob, SharedStore};
use crate::model::{Engine as EngineKind, NewDownload, NewTorrent, Priority, Status};
use crate::store::Store;

const FILE_A: &str = "a.bin";
const FILE_B: &str = "b.bin";
const WAIT: Duration = Duration::from_secs(60);

/// The bytes of a test file. A pattern per file shows if two files get mixed up.
fn content(seed: u8, len: usize) -> Vec<u8> {
    (0..len).map(|n| (n % 251) as u8 ^ seed).collect()
}

/// A seeder on localhost that shares the folder `pack` with two files.
struct Seeder {
    session: Arc<Session>,
    torrent: Vec<u8>,
    // The session keeps reading the files, so the folder must outlive it.
    _dir: tempfile::TempDir,
}

async fn start_seeder() -> Seeder {
    let dir = tempfile::tempdir().expect("seed dir");
    let pack = dir.path().join("pack");
    std::fs::create_dir(&pack).expect("pack dir");
    std::fs::write(pack.join(FILE_A), content(1, 300_000)).expect("file a");
    std::fs::write(pack.join(FILE_B), content(2, 120_000)).expect("file b");
    let made = create_torrent(
        &pack,
        // Small pieces, so a piece shared by two files stays a small part of one.
        CreateTorrentOptions {
            piece_length: Some(16 * 1024),
            ..CreateTorrentOptions::default()
        },
        &BlockingSpawner::new(1),
    )
    .await
    .expect("create torrent");
    let torrent = made.as_bytes().expect("torrent bytes").to_vec();
    let mut options = SessionOptions::default();
    make_local_only(&mut options);
    let session = Session::new_with_opts(dir.path().to_path_buf(), options)
        .await
        .expect("seeder session");
    let seed = AddTorrentOptions {
        output_folder: Some(pack.to_string_lossy().into_owned()),
        overwrite: true,
        ..AddTorrentOptions::default()
    };
    let seeding = session
        .add_torrent(AddTorrent::from_bytes(torrent.clone()), Some(seed))
        .await
        .expect("seed the torrent")
        .into_handle()
        .expect("handle");
    // Peers see an empty seeder until its files are checked.
    seeding.wait_until_completed().await.expect("seeder ready");
    Seeder {
        session,
        torrent,
        _dir: dir,
    }
}

struct Leech {
    engine: TorrentEngine,
    store: SharedStore,
    id: i64,
    dir: tempfile::TempDir,
}

fn leech(torrent: &[u8]) -> Leech {
    let meta = parse_torrent_bytes(torrent).expect("meta");
    let store = Store::open_in_memory().expect("store");
    let id = store
        .insert(&NewDownload {
            url: "magnet:?xt=urn:btih:x".to_owned(),
            file_name: meta.name.clone(),
            save_dir: PathBuf::from("/unused"),
            total_bytes: Some(meta.total_bytes),
            priority: Priority::Normal,
            engine: EngineKind::Torrent,
            video: None,
            torrent: Some(NewTorrent {
                info_hash: meta.info_hash,
                files: vec![0, 1],
                bytes: torrent.to_vec(),
            }),
            created_at: 1,
            checksum: None,
        })
        .expect("insert");
    let dir = tempfile::tempdir().expect("leech dir");
    Leech {
        engine: TorrentEngine::local_only(dir.path().join("session")),
        store: Arc::new(Mutex::new(store)),
        id,
        dir,
    }
}

impl Leech {
    fn spec(&self, torrent: &[u8], files: Vec<usize>, peers: Vec<SocketAddr>) -> TorrentJobSpec {
        TorrentJobSpec {
            torrent_bytes: torrent.to_vec(),
            save_dir: self.dir.path().join("downloads"),
            files,
            stop_sharing_when_done: true,
            initial_peers: peers,
        }
    }

    async fn start(&self, spec: TorrentJobSpec, cancel: CancellationToken) -> RunningJob {
        spawn_torrent_job(
            &Handle::current(),
            self.engine.clone(),
            Arc::clone(&self.store),
            self.id,
            spec,
            cancel,
            Throttle::unlimited(),
        )
        .await
        .expect("spawn")
    }

    fn row(&self) -> crate::model::Download {
        lock_store(&self.store).list().expect("list").remove(0)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join("downloads").join("pack").join(name)
    }
}

/// Follow the events until the job ends. Returns every event seen.
async fn finish(mut job: RunningJob) -> Vec<ProgressEvent> {
    let mut seen = Vec::new();
    let drain = async {
        while let Some(event) = job.events.recv().await {
            seen.push(event);
        }
        drop((&mut job.task).await);
    };
    tokio::time::timeout(WAIT, drain)
        .await
        .expect("the job did not end in time");
    seen
}

fn seeder_addr(seeder: &Seeder) -> SocketAddr {
    seeder.session.listen_addr().expect("seeder address")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_torrent_downloads_from_a_local_seeder() {
    let seeder = start_seeder().await;
    let leech = leech(&seeder.torrent);
    let spec = leech.spec(&seeder.torrent, vec![0, 1], vec![seeder_addr(&seeder)]);

    let job = leech.start(spec, CancellationToken::new()).await;
    let events = finish(job).await;

    let row = leech.row();
    assert_eq!(row.status, Status::Completed, "{:?}", row.error);
    assert_eq!(row.downloaded_bytes, 420_000);
    assert_eq!(row.total_bytes, Some(420_000));
    assert_eq!(
        std::fs::read(leech.file(FILE_A)).expect("a"),
        content(1, 300_000)
    );
    assert_eq!(
        std::fs::read(leech.file(FILE_B)).expect("b"),
        content(2, 120_000)
    );
    assert!(events.iter().all(|e| e.total_bytes == Some(420_000)));
    assert!(events.iter().all(|e| e.segments.is_empty()));
    assert!(
        events.iter().any(|e| e.peers.is_some()),
        "no event carried a peer count"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_chosen_files_are_downloaded() {
    let seeder = start_seeder().await;
    let leech = leech(&seeder.torrent);
    // The torrent lists the files in the order the folder walk found them.
    let meta = parse_torrent_bytes(&seeder.torrent).expect("meta");
    let wanted = meta
        .files
        .iter()
        .find(|file| file.path == FILE_B)
        .expect("file b")
        .index;
    let spec = leech.spec(&seeder.torrent, vec![wanted], vec![seeder_addr(&seeder)]);

    let job = leech.start(spec, CancellationToken::new()).await;
    finish(job).await;

    let row = leech.row();
    assert_eq!(row.status, Status::Completed, "{:?}", row.error);
    assert_eq!(row.total_bytes, Some(120_000));
    assert_eq!(
        std::fs::read(leech.file(FILE_B)).expect("b"),
        content(2, 120_000)
    );
    // A piece can cover the end of the unchecked file, so only the rest is proof.
    let skipped = std::fs::read(leech.file(FILE_A)).unwrap_or_default();
    assert_ne!(
        skipped,
        content(1, 300_000),
        "the unchecked file was downloaded"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_torrent_pauses_when_stop_sharing_is_on() {
    let seeder = start_seeder().await;
    let leech = leech(&seeder.torrent);
    let spec = leech.spec(&seeder.torrent, vec![0, 1], vec![seeder_addr(&seeder)]);

    finish(leech.start(spec, CancellationToken::new()).await).await;

    let session = leech.engine.session().await.expect("session");
    let hash = parse_torrent_bytes(&seeder.torrent)
        .expect("meta")
        .info_hash;
    let torrent = session
        .get(librqbit::dht::Id20::from_str(&hash).expect("hash").into())
        .expect("still in the session");
    assert!(matches!(torrent.stats().state, TorrentStatsState::Paused));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_torrent_keeps_seeding_when_stop_sharing_is_off() {
    let seeder = start_seeder().await;
    let leech = leech(&seeder.torrent);
    let mut spec = leech.spec(&seeder.torrent, vec![0, 1], vec![seeder_addr(&seeder)]);
    spec.stop_sharing_when_done = false;

    finish(leech.start(spec, CancellationToken::new()).await).await;

    let session = leech.engine.session().await.expect("session");
    let hash = parse_torrent_bytes(&seeder.torrent)
        .expect("meta")
        .info_hash;
    let torrent = session
        .get(librqbit::dht::Id20::from_str(&hash).expect("hash").into())
        .expect("still in the session");
    assert!(matches!(torrent.stats().state, TorrentStatsState::Live));
}

async fn state_of(leech: &Leech, torrent: &[u8]) -> TorrentStatsState {
    let session = leech.engine.session().await.expect("session");
    let hash = parse_torrent_bytes(torrent).expect("meta").info_hash;
    session
        .get(librqbit::dht::Id20::from_str(&hash).expect("hash").into())
        .expect("in the session")
        .stats()
        .state
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_pauses_the_torrent_and_a_new_job_wakes_it_up() {
    let seeder = start_seeder().await;
    let leech = leech(&seeder.torrent);
    // No peer is known, so the download cannot finish.
    let idle = || leech.spec(&seeder.torrent, vec![0, 1], Vec::new());
    let cancel = CancellationToken::new();

    let job = leech.start(idle(), cancel.clone()).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    cancel.cancel();
    finish(job).await;

    // The caller owns the status after a cancel, as for the other engines.
    assert_eq!(leech.row().status, Status::Downloading);
    assert!(matches!(
        state_of(&leech, &seeder.torrent).await,
        TorrentStatsState::Paused
    ));
    let cancel = CancellationToken::new();
    let job = leech.start(idle(), cancel.clone()).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(matches!(
        state_of(&leech, &seeder.torrent).await,
        TorrentStatsState::Live
    ));
    cancel.cancel();
    finish(job).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_torrent_keeps_its_files() {
    let seeder = start_seeder().await;
    let leech = leech(&seeder.torrent);
    let spec = leech.spec(&seeder.torrent, vec![0, 1], vec![seeder_addr(&seeder)]);
    finish(leech.start(spec, CancellationToken::new()).await).await;
    let hash = parse_torrent_bytes(&seeder.torrent)
        .expect("meta")
        .info_hash;

    leech.engine.remove(&hash).await.expect("remove");

    let session = leech.engine.session().await.expect("session");
    let id20 = librqbit::dht::Id20::from_str(&hash).expect("hash");
    assert!(session.get(id20.into()).is_none());
    assert!(leech.file(FILE_A).is_file());
    // Removing again is not an error.
    leech.engine.remove(&hash).await.expect("remove twice");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_with_a_broken_torrent_fails_before_it_runs() {
    let seeder = start_seeder().await;
    let leech = leech(&seeder.torrent);
    let spec = leech.spec(b"garbage", vec![0], Vec::new());

    let result = spawn_torrent_job(
        &Handle::current(),
        leech.engine.clone(),
        Arc::clone(&leech.store),
        leech.id,
        spec,
        CancellationToken::new(),
        Throttle::unlimited(),
    )
    .await;

    assert!(matches!(result, Err(EngineError::Torrent(_))));
    assert_eq!(leech.row().status, Status::Queued);
}
