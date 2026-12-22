//! Dev-only preview: renders the real UI components to static HTML with the real CSS,
//! so headless Chrome can screenshot them. It is an example, so it never ships in the app.
//!
//! Run `examples/ui_preview.sh` to render the pages and take the screenshots.
// The app modules are pulled in by path to reach the real components. Most of their
// items are not used here, so dead code is expected.
#![allow(dead_code, unused_imports)]

#[path = "../src/clipboard.rs"]
mod clipboard;
#[path = "../src/diagnostics.rs"]
mod diagnostics;
#[path = "../src/folder_picker.rs"]
mod folder_picker;
#[path = "../src/format.rs"]
mod format;
#[path = "../src/notify.rs"]
mod notify;
#[path = "../src/reveal.rs"]
mod reveal;
#[path = "../src/services/mod.rs"]
mod services;
#[path = "../src/single_instance/mod.rs"]
mod single_instance;
#[path = "../src/torrent_picker.rs"]
mod torrent_picker;
#[path = "../src/tray.rs"]
mod tray;
#[path = "../src/ui/mod.rs"]
mod ui;

use std::collections::HashMap;
use std::error::Error;
use std::path::PathBuf;
use std::time::Duration;

use dioxus::prelude::*;
use fetchstorm_core::category::Category;
use fetchstorm_core::check::LinkCheck;
use fetchstorm_core::engine::{ProgressEvent, Segment, SpeedTest};
use fetchstorm_core::model::{
    CookieBrowser, Download, Engine, HistoryEntry, Priority, Status, Theme,
};
use fetchstorm_core::schedule::Schedule;
use fetchstorm_core::torrent::{TorrentFile, TorrentMeta};
use fetchstorm_core::video::{MediaInfo, PlaylistEntry, Quality, SubtitleLang};

use ui::about::AboutDialog;
use ui::add_plan::CheckRow;
use ui::check_row::CheckRowView;
use ui::download_list::{DownloadList, RowActions};
use ui::extension_helper::ExtensionHelper;
use ui::header::Header;
use ui::history::HistoryView;
use ui::page_links::{PageList, PageListView};
use ui::scheduler_dialog::SchedulerDialog;
use ui::settings_dialog::types::Section;
use ui::settings_dialog::SettingsDialog;
use ui::sidebar::Sidebar;
use ui::status_bar::StatusBar;
use ui::update_banner::UpdateBanner;
use ui::{StatusFilter, View};

const STYLESHEET: &str = concat!(
    include_str!("../assets/main.css"),
    "\n",
    include_str!("../assets/about.css"),
    "\n",
    include_str!("../assets/extension_helper.css"),
    "\n",
    include_str!("../assets/scheduler.css"),
    "\n",
    include_str!("../assets/update_banner.css"),
);
const DEFAULT_OUT_DIR: &str = "target/ui-preview";
const NO_FOLDER: &str = "/home/user/Downloads";
const LONG_NAME: &str =
    "The.Complete.Documentary.Collection.Season.01.Episode.04.Extended.Cut.2160p.HDR.x265-GROUP.mkv";

/// What the page shows besides the main view.
#[derive(Clone, Copy, PartialEq)]
enum Scene {
    Main,
    MainEmpty,
    MainNotices,
    MainMenuOpen,
    AddInput,
    AddPatterns,
    AddPatternError,
    AddReview,
    AddReviewSubtitles,
    AddReviewVideo,
    AddPage,
    AddPageError,
    Refresh,
    RefreshError,
    RefreshAccepted,
    ConfirmDelete,
    QuitConfirm,
    QuitConfirmOne,
    PairRequest,
    Settings,
    SettingsError,
    SettingsDownloads,
    SettingsVideo,
    SettingsPhone,
    SchedulerLight,
    AboutLight,
    ExtensionLight,
    Scheduler,
    About,
    Extension,
    MainLight,
    SettingsLight,
    History,
    HistoryLight,
    HistoryEmpty,
}

const SCENES: [(&str, Scene); 35] = [
    ("main", Scene::Main),
    ("main-empty", Scene::MainEmpty),
    ("main-notices", Scene::MainNotices),
    ("main-menu", Scene::MainMenuOpen),
    ("add-input", Scene::AddInput),
    ("add-patterns", Scene::AddPatterns),
    ("add-pattern-error", Scene::AddPatternError),
    ("add-review", Scene::AddReview),
    ("add-review-subtitles", Scene::AddReviewSubtitles),
    ("add-review-video", Scene::AddReviewVideo),
    ("add-page", Scene::AddPage),
    ("add-page-error", Scene::AddPageError),
    ("refresh", Scene::Refresh),
    ("refresh-error", Scene::RefreshError),
    ("refresh-accepted", Scene::RefreshAccepted),
    ("confirm-delete", Scene::ConfirmDelete),
    ("quit-confirm", Scene::QuitConfirm),
    ("quit-confirm-one", Scene::QuitConfirmOne),
    ("pair-request", Scene::PairRequest),
    ("settings", Scene::Settings),
    ("settings-error", Scene::SettingsError),
    ("settings-downloads", Scene::SettingsDownloads),
    ("settings-video", Scene::SettingsVideo),
    ("settings-phone", Scene::SettingsPhone),
    ("scheduler-light", Scene::SchedulerLight),
    ("about-light", Scene::AboutLight),
    ("extension-light", Scene::ExtensionLight),
    ("scheduler", Scene::Scheduler),
    ("about", Scene::About),
    ("extension", Scene::Extension),
    ("main-light", Scene::MainLight),
    ("settings-light", Scene::SettingsLight),
    ("history", Scene::History),
    ("history-light", Scene::HistoryLight),
    ("history-empty", Scene::HistoryEmpty),
];

impl Scene {
    fn is_light(self) -> bool {
        matches!(
            self,
            Scene::MainLight
                | Scene::SettingsLight
                | Scene::SchedulerLight
                | Scene::AboutLight
                | Scene::ExtensionLight
                | Scene::HistoryLight
        )
    }

    fn is_history(self) -> bool {
        matches!(
            self,
            Scene::History | Scene::HistoryLight | Scene::HistoryEmpty
        )
    }
}

const SECONDS_PER_DAY: i64 = 86_400;

/// Finished downloads spread over the last weeks, with a busy day and a few categories.
fn history_entries() -> Vec<HistoryEntry> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    let items = [
        ("ubuntu-24.04-desktop-amd64.iso", 6_200_000_000_u64, 1_i64),
        ("Documentary.S01E04.2160p.mkv", 4_100_000_000, 1),
        ("project-archive.zip", 880_000_000, 2),
        ("manual.pdf", 12_000_000, 3),
        ("album-flac.zip", 640_000_000, 6),
        ("setup-installer.exe", 310_000_000, 9),
        ("podcast-episode.mp3", 58_000_000, 9),
        ("slides.pptx", 22_000_000, 14),
        ("dataset.tar.gz", 1_900_000_000, 19),
        ("notes.txt", 40_000, 27),
    ];
    items
        .iter()
        .enumerate()
        .map(|(index, (name, size, days_ago))| {
            let mut done = download(
                100 + index as i64,
                name,
                Status::Completed,
                Engine::Http,
                *size,
                *size,
            );
            // A plausible running time, about 20 MB/s.
            done.active_secs = size / 20_000_000 + 3;
            HistoryEntry {
                download: done,
                finished_at: now - days_ago * SECONDS_PER_DAY,
            }
        })
        .collect()
}

fn download(
    id: i64,
    name: &str,
    status: Status,
    engine: Engine,
    total: u64,
    done: u64,
) -> Download {
    Download {
        id,
        url: format!("https://example.com/{name}"),
        file_name: name.to_owned(),
        save_dir: PathBuf::from(NO_FOLDER),
        total_bytes: Some(total),
        downloaded_bytes: done,
        status,
        priority: Priority::Normal,
        engine,
        video: None,
        torrent: None,
        created_at: 0,
        checksum: None,
        checksum_verified: false,
        active_secs: 0,
        error: None,
    }
}

fn sample_downloads() -> Vec<Download> {
    const MB: u64 = 1024 * 1024;
    let mut high = download(
        2,
        "ubuntu-24.04.1-desktop-amd64.iso",
        Status::Downloading,
        Engine::Http,
        5800 * MB,
        2900 * MB,
    );
    high.priority = Priority::High;
    let mut failed = download(
        6,
        "broken-link-archive.zip",
        Status::Failed,
        Engine::Http,
        120 * MB,
        12 * MB,
    );
    failed.error = Some("connection reset by peer while reading the response body".to_owned());
    let mut low = download(
        7,
        "photos-2023.tar",
        Status::Paused,
        Engine::Http,
        900 * MB,
        300 * MB,
    );
    low.priority = Priority::Low;
    let mut verified = download(
        1,
        "report-final.pdf",
        Status::Completed,
        Engine::Http,
        4 * MB,
        4 * MB,
    );
    verified.checksum_verified = true;
    verified.active_secs = 252;
    let mut mismatch = download(
        8,
        "tool-installer-2.4.0.msi",
        Status::Failed,
        Engine::Http,
        48 * MB,
        48 * MB,
    );
    mismatch.error = Some("Checksum mismatch".to_owned());
    let mut noticed = download(
        9,
        "Lecture 04 - Signals and Systems.mkv",
        Status::Completed,
        Engine::Video,
        220 * MB,
        220 * MB,
    );
    noticed.error = Some("Not on the site: Urdu subtitles".to_owned());
    noticed.active_secs = 95;
    vec![
        verified,
        noticed,
        high,
        download(
            3,
            LONG_NAME,
            Status::Downloading,
            Engine::Video,
            3400 * MB,
            800 * MB,
        ),
        download(
            4,
            "Big.Buck.Bunny.1080p.torrent",
            Status::Downloading,
            Engine::Torrent,
            700 * MB,
            210 * MB,
        ),
        download(
            5,
            "queued-installer.exe",
            Status::Queued,
            Engine::Http,
            90 * MB,
            0,
        ),
        failed,
        mismatch,
        low,
    ]
}

fn live_progress() -> HashMap<i64, ProgressEvent> {
    const MB: u64 = 1024 * 1024;
    let event = |done: u64, total: u64, speed: u64, eta: u64, parts: usize, peers: Option<u32>| {
        ProgressEvent {
            downloaded_bytes: done,
            total_bytes: Some(total),
            speed_bytes_per_sec: speed,
            eta_secs: Some(eta),
            segments: (0..parts)
                .map(|_| Segment {
                    start: 0,
                    end: Some(1),
                    downloaded: 0,
                })
                .collect(),
            validator: None,
            notice: None,
            peers,
        }
    };
    HashMap::from([
        (2, event(2900 * MB, 5800 * MB, 12 * MB, 241, 8, None)),
        (3, event(800 * MB, 3400 * MB, 6 * MB, 433, 0, None)),
        (4, event(210 * MB, 700 * MB, 3 * MB, 163, 0, Some(14))),
    ])
}

fn subtitle(code: &str, name: &str, auto: bool) -> SubtitleLang {
    SubtitleLang {
        code: code.to_owned(),
        name: name.to_owned(),
        auto,
    }
}

fn review_rows() -> Vec<CheckRow> {
    const MB: u64 = 1024 * 1024;
    let mut http =
        CheckRow::pending("https://example.com/files/ubuntu-24.04.1-desktop-amd64.iso".to_owned());
    http.finish(LinkCheck {
        url: http.url.clone(),
        engine: Engine::Http,
        title: Some("ubuntu-24.04.1-desktop-amd64.iso".to_owned()),
        size: Some(5800 * MB),
        resumable: Some(true),
        speed: Some(SpeedTest {
            bytes: 2 * MB,
            elapsed: Duration::from_secs(1),
        }),
        media: None,
        torrent: None,
        error: None,
    });
    http.checksum =
        "sha256:2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae".to_owned();
    let mut bad_checksum = CheckRow::pending("https://example.com/files/tool-2.4.0.msi".to_owned());
    bad_checksum.finish(LinkCheck {
        url: bad_checksum.url.clone(),
        engine: Engine::Http,
        title: Some("tool-2.4.0.msi".to_owned()),
        size: Some(48 * MB),
        resumable: Some(true),
        speed: None,
        media: None,
        torrent: None,
        error: None,
    });
    bad_checksum.checksum = "sha256:abc123".to_owned();
    let mut video = CheckRow::pending("https://www.youtube.com/watch?v=example".to_owned());
    video.finish(LinkCheck {
        url: video.url.clone(),
        engine: Engine::Video,
        title: Some(LONG_NAME.to_owned()),
        size: Some(300 * MB),
        resumable: None,
        speed: None,
        media: Some(MediaInfo::Video {
            title: LONG_NAME.to_owned(),
            qualities: vec![
                Quality {
                    height: 1080,
                    size: Some(300 * MB),
                },
                Quality {
                    height: 720,
                    size: Some(180 * MB),
                },
            ],
            subtitles: vec![
                subtitle("en", "English", false),
                subtitle("fr", "French", false),
                subtitle("pt-BR", "Portuguese (Brazil)", true),
            ],
            audio_langs: vec!["en".to_owned(), "hi".to_owned(), "pt-BR".to_owned()],
        }),
        torrent: None,
        error: None,
    });
    // The longest label, so the preview shows how the select copes with it.
    video.choice.subtitles = vec![
        subtitle("en", "English", false),
        subtitle("pt-BR", "Portuguese (Brazil)", true),
    ];
    video.choice.audio_lang = Some("hi".to_owned());
    let meta = TorrentMeta {
        info_hash: "0".repeat(40),
        name: "Big Buck Bunny".to_owned(),
        total_bytes: 700 * MB,
        files: vec![
            TorrentFile {
                index: 0,
                path: "Big Buck Bunny/Big.Buck.Bunny.1080p.mkv".to_owned(),
                size: 650 * MB,
            },
            TorrentFile {
                index: 1,
                path: "Big Buck Bunny/subtitles/English.srt".to_owned(),
                size: 50_000,
            },
        ],
        bytes: Vec::new(),
    };
    let torrent = CheckRow::from_torrent_file("/home/user/Downloads/big-buck-bunny.torrent", meta);
    let mut failed = CheckRow::pending(
        "https://example.com/missing/file-that-does-not-exist-anywhere.zip".to_owned(),
    );
    failed.finish(LinkCheck {
        url: failed.url.clone(),
        engine: Engine::Http,
        title: None,
        size: None,
        resumable: None,
        speed: None,
        media: None,
        torrent: None,
        error: Some("The server answered 404 Not Found.".to_owned()),
    });
    let pending = CheckRow::pending("https://example.com/slow/archive.7z".to_owned());
    vec![http, bad_checksum, video, torrent, failed, pending]
}

#[derive(Clone, PartialEq, Props)]
struct PreviewProps {
    scene: Scene,
}

/// The same tree as `ui::App`, with fixed data instead of services.
#[component]
fn Preview(props: PreviewProps) -> Element {
    let scene = props.scene;
    let filter = use_signal(|| StatusFilter::All);
    let category = use_signal(|| None::<Category>);
    let selected = use_signal(|| Some(2_i64));
    let view = use_signal(|| {
        if scene.is_history() {
            View::History
        } else {
            View::Downloads
        }
    });
    let query = use_signal(String::new);
    let live = use_signal(live_progress);
    let rows = if scene == Scene::MainEmpty {
        Vec::new()
    } else {
        sample_downloads()
    };
    let total_speed: u64 = live.read().values().map(|e| e.speed_bytes_per_sec).sum();
    let review = use_signal(|| Some(review_rows()));
    // The video card alone, so a small window shows all of it.
    let video_review = use_signal(|| Some(vec![review_rows().swap_remove(2)]));

    rsx! {
        div { class: "app",
            Sidebar {
                downloads: rows.clone(),
                filter,
                category,
                selected,
                view,
                on_settings: |()| {},
                on_scheduler: |()| {},
                on_extension: |()| {},
                on_about: |()| {},
            }
            div { class: "content",
                if scene == Scene::MainNotices {
                    div { class: "banner", role: "alert",
                        "Cannot open the file manager. Check that a file manager is installed and try again later."
                    }
                    UpdateBanner { version: "0.2.0".to_owned(), on_download: |()| {}, on_later: |()| {} }
                }
                if scene.is_history() {
                    HistoryView {
                        entries: if scene == Scene::HistoryEmpty { Vec::new() } else { history_entries() },
                        on_open_folder: |_| {},
                        on_remove: |_| {},
                    }
                } else {
                Header {
                    title: "All downloads".to_owned(),
                    count: rows.len(),
                    query,
                    on_add: |()| {},
                    on_pause_all: |()| {},
                    on_resume_all: |()| {},
                }
                DownloadList {
                    downloads: rows.clone(),
                    has_any: !rows.is_empty(),
                    live,
                    selected,
                    actions: RowActions {
                        pause: EventHandler::new(|_| {}),
                        resume: EventHandler::new(|_| {}),
                        delete: EventHandler::new(|_| {}),
                        show_folder: EventHandler::new(|_| {}),
                        priority: EventHandler::new(|_| {}),
                        copy_sha256: EventHandler::new(|_| {}),
                        refresh_link: EventHandler::new(|_| {}),
                    },
                    on_add: |()| {},
                }
                }
                StatusBar {
                    downloads: rows,
                    total_speed,
                    yt_dlp_found: scene != Scene::MainNotices,
                    clipboard_watch: true,
                    scheduler: Some("on, starts 02:00".to_owned()),
                }
            }
            if scene == Scene::MainNotices {
                div { class: "clip-popup", role: "status",
                    p { "Download 2 links?" }
                    button { class: "btn btn-primary", r#type: "button", "Add" }
                    button { class: "btn", r#type: "button", "Ignore" }
                }
            }
            match scene {
                Scene::AddInput => rsx! {
                    AddInputDialog {
                        text: String::new(),
                        hint: None,
                        problem: None,
                        error: Some("Paste at least one link.".to_owned()),
                    }
                },
                Scene::AddPatterns => rsx! {
                    AddInputDialog {
                        text: PATTERN_TEXT.to_owned(),
                        hint: Some("204 links".to_owned()),
                        problem: None,
                        error: None,
                    }
                },
                Scene::AddPatternError => rsx! {
                    AddInputDialog {
                        text: format!("{PATTERN_TEXT}\nhttps://example.com/set[1-99999]/photo[a-z].jpg"),
                        hint: None,
                        problem: Some(
                            "These links make more than 1000 links. Use smaller ranges.".to_owned(),
                        ),
                        error: None,
                    }
                },
                Scene::AddReview | Scene::AddReviewSubtitles => rsx! { AddReviewDialog { rows: review } },
                Scene::AddReviewVideo => rsx! { AddReviewDialog { rows: video_review } },
                Scene::AddPage | Scene::AddPageError => rsx! {
                    PageDialog { error: (scene == Scene::AddPageError).then(|| {
                        "the page is bigger than 5 MiB".to_owned()
                    }) }
                },
                Scene::Refresh | Scene::RefreshError | Scene::RefreshAccepted => rsx! {
                    RefreshPreview { scene }
                },
                Scene::ConfirmDelete => rsx! {
                    ui::confirm_delete::ConfirmDelete {
                        download: sample_downloads().swap_remove(1),
                        on_confirm: |_| {},
                        on_close: |()| {},
                    }
                },
                Scene::QuitConfirm | Scene::QuitConfirmOne => rsx! {
                    ui::quit_confirm::QuitConfirm {
                        running: if scene == Scene::QuitConfirm { 2 } else { 1 },
                        on_confirm: |()| {},
                        on_close: |()| {},
                    }
                },
                Scene::PairRequest => rsx! {
                    ui::pair_dialog::PairDialog { on_allow: |()| {}, on_deny: |()| {} }
                },
                Scene::Settings
                | Scene::SettingsError
                | Scene::SettingsDownloads
                | Scene::SettingsVideo
                | Scene::SettingsPhone
                | Scene::SettingsLight => rsx! {
                    SettingsDialog {
                        start_section: match scene {
                            Scene::SettingsDownloads => Section::Downloads,
                            Scene::SettingsVideo => Section::Video,
                            Scene::SettingsPhone => Section::Phone,
                            _ => Section::General,
                        },
                        current: Some(PathBuf::from("/home/user/Downloads/a/very/long/folder/path/that/goes/deep/into/the/disk")),
                        current_limit: 3,
                        current_speed_limit: Some(2 * 1024 * 1024),
                        current_stop_sharing: true,
                        current_clipboard_watch: true,
                        current_close_to_tray: false,
                        current_notifications: true,
                        current_update_check: true,
                        current_video_browser: Some(CookieBrowser::Firefox),
                        current_sort_downloads: true,
                        current_theme: if scene == Scene::SettingsLight { Theme::Light } else { Theme::Dark },
                        current_remote_enabled: true,
                        current_remote_port: 51736,
                        remote_error: None,
                        remote_info: Some(services::RemoteInfo {
                            url: Some("http://192.168.1.20:51736".to_owned()),
                            port: 51736,
                            pin: "493021".to_owned(),
                        }),
                        on_new_pin: |()| {},
                        error: (scene == Scene::SettingsError)
                            .then(|| "Cannot save the settings: the folder is read-only.".to_owned()),
                        busy: false,
                        on_save: |_| {},
                        on_close: |()| {},
                    }
                },
                Scene::Scheduler | Scene::SchedulerLight => rsx! {
                    SchedulerDialog {
                        current: Schedule {
                            start_enabled: true,
                            stop_enabled: true,
                            days: [true, true, true, true, true, false, false],
                            ..Schedule::default()
                        },
                        error: None,
                        on_save: |_| {},
                        on_close: |()| {},
                    }
                },
                Scene::About | Scene::AboutLight => rsx! { AboutDialog { on_close: |()| {} } },
                Scene::Extension | Scene::ExtensionLight => rsx! {
                    ExtensionHelper {
                        folder_path: "/home/user/Projects/fetchstorm/extension/with/a/long/path/to/the/folder".to_owned(),
                        xpi_path: "/tmp/fetchstorm.xpi".to_owned(),
                        paired: 2,
                        on_forget: |()| {},
                        on_close: |()| {},
                    }
                },
                _ => rsx! {},
            }
        }
    }
}

const PATTERN_TEXT: &str = "https://example.com/photos/img[001-200].jpg\nhttps://example.com/docs/part[a-c].pdf\nhttps://example.com/files/readme.txt";

/// Mirrors the first step of `ui::add_dialog::AddDialog`. The real one needs the services.
#[component]
fn AddInputDialog(
    text: String,
    hint: Option<String>,
    problem: Option<String>,
    error: Option<String>,
) -> Element {
    rsx! {
        div { class: "overlay",
            form { class: "dialog", role: "dialog", "aria-modal": "true",
                h2 { class: "dialog-title", "Add links" }
                label { class: "dialog-label", r#for: "add-links", "Links" }
                textarea {
                    id: "add-links",
                    class: "input textarea",
                    rows: "7",
                    placeholder: "Paste links here, one per line",
                    spellcheck: "false",
                    "{text}"
                }
                if let Some(hint) = hint {
                    p { class: "dialog-hint", "{hint}" }
                }
                if let Some(problem) = problem {
                    p { class: "dialog-error", role: "alert", "{problem}" }
                }
                div { class: "dialog-tools",
                    button { class: "btn", r#type: "button", "Add from page" }
                    button { class: "btn", r#type: "button", "Open .torrent file" }
                }
                if let Some(error) = error {
                    p { class: "dialog-error", role: "alert", "{error}" }
                }
                div { class: "dialog-folder-row",
                    p { class: "dialog-folder", "Save to: {NO_FOLDER}" }
                    button { class: "btn", r#type: "button", "Change" }
                }
                div { class: "dialog-actions",
                    button { class: "btn", r#type: "button", "Cancel" }
                    button { class: "btn btn-primary", r#type: "submit", "Check links" }
                }
            }
        }
    }
}

fn page_links() -> PageList {
    let mut list = PageList::new(
        [
            "https://cdn.kernel.org/pub/linux/kernel/v6.x/",
            "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.12.tar.xz",
            "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.12.tar.sign",
            "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.12.1.tar.xz",
            "https://cdn.kernel.org/pub/linux/kernel/v6.x/patch-6.12.xz",
            "https://example.com/a/very/long/path/that/keeps/going/and/going/until/it/must/be/cut/off/by/the/dialog/edge/archive-2024-final.zip",
            "https://example.com/downloads/tool-2.4.0.msi",
            "https://example.com/static/logo.png",
        ]
        .map(str::to_owned)
        .to_vec(),
    );
    list.set_picked(1, true);
    list.set_picked(3, true);
    list.set_picked(5, true);
    list
}

/// Mirrors `ui::page_links::PageLinksDialog`, with the real list view. The real one needs the services.
#[component]
fn PageDialog(error: Option<String>) -> Element {
    let list = use_signal(page_links);
    let loaded = error.is_none();
    let picked = list.read().picked_links().len();
    rsx! {
        div { class: "overlay",
            form { class: "dialog dialog-wide", role: "dialog", "aria-modal": "true",
                h2 { class: "dialog-title", "Add from page" }
                label { class: "dialog-label", r#for: "page-url", "Page address" }
                div { class: "page-url-row",
                    input {
                        id: "page-url",
                        class: "input",
                        r#type: "url",
                        value: "https://cdn.kernel.org/pub/linux/kernel/v6.x/",
                    }
                    button { class: "btn", r#type: "button", "Get links" }
                }
                if let Some(message) = error {
                    p { class: "dialog-error", role: "alert", "{message}" }
                }
                if loaded {
                    PageListView { list, disabled: false }
                }
                div { class: "dialog-actions",
                    button { class: "btn", r#type: "button", "Back" }
                    button {
                        class: "btn btn-primary",
                        r#type: "button",
                        disabled: picked == 0,
                        "Use {picked} links"
                    }
                }
            }
        }
    }
}

/// Mirrors `ui::refresh_dialog::RefreshDialog`. The real one needs the services.
#[component]
fn RefreshPreview(scene: Scene) -> Element {
    let accepted = scene == Scene::RefreshAccepted;
    rsx! {
        div { class: "overlay",
            form { class: "dialog", role: "dialog", "aria-modal": "true",
                h2 { class: "dialog-title", "Refresh link" }
                p { class: "dialog-folder", "ubuntu-24.04.1-desktop-amd64.iso" }
                p { class: "dialog-hint", "{ui::refresh_dialog::EXPLANATION}" }
                label { class: "dialog-label", r#for: "refresh-url", "New link" }
                input {
                    id: "refresh-url",
                    class: "input",
                    r#type: "url",
                    disabled: accepted,
                    value: if scene == Scene::Refresh { "" } else { "https://mirror.example.org/new/ubuntu-24.04.1-desktop-amd64.iso?token=8f3a9c" },
                    placeholder: "https://example.com/new-link/file.zip",
                }
                if scene == Scene::RefreshError {
                    p { class: "dialog-error", role: "alert",
                        "the new link is not the same file: its size is 5800000 bytes, but this download is 6081740800 bytes."
                    }
                }
                if accepted {
                    p { class: "dialog-success", role: "status",
                        "The link was updated. Resume or retry the download to continue."
                    }
                    p { class: "dialog-warning", role: "status",
                        "Warning: The server sends no ETag or Last-Modified, so only the size could be checked."
                    }
                }
                div { class: "dialog-actions",
                    if accepted {
                        button { class: "btn btn-primary", r#type: "button", "Done" }
                    } else {
                        button { class: "btn", r#type: "button", "Cancel" }
                        button { class: "btn btn-primary", r#type: "submit", "Refresh link" }
                    }
                }
            }
        }
    }
}

/// Mirrors the review step of `ui::add_dialog::AddDialog`, with the real row view.
#[component]
fn AddReviewDialog(rows: ui::check_row::Rows) -> Element {
    let list = rows().unwrap_or_default();
    rsx! {
        div { class: "overlay",
            form { class: "dialog dialog-wide", role: "dialog", "aria-modal": "true",
                h2 { class: "dialog-title", "Add links" }
                div { class: "check-list",
                    for (index, row) in list.into_iter().enumerate() {
                        CheckRowView { key: "{index}", index, row, rows, disabled: false }
                    }
                }
                p { class: "dialog-error", role: "alert", "1 link(s) could not be added." }
                div { class: "dialog-folder-row",
                    p { class: "dialog-folder", "Save to: {NO_FOLDER}" }
                    button { class: "btn", r#type: "button", "Change" }
                }
                div { class: "dialog-actions",
                    button { class: "btn", r#type: "button", "Cancel" }
                    button { class: "btn", r#type: "button", "Back" }
                    button { class: "btn btn-primary", r#type: "submit", disabled: true, "Add 3 downloads" }
                }
            }
        }
    }
}

/// Marks the second row's menu as open and its row as active, like a click would.
fn open_second_menu(body: &str) -> String {
    const MENU: &str = "class=\"menu\"";
    let Some(first) = body.find(MENU) else {
        return body.to_owned();
    };
    let after_first = first + MENU.len();
    let Some(offset) = body[after_first..].find(MENU) else {
        return body.to_owned();
    };
    let at = after_first + offset;
    format!(
        "{}class=\"menu open\"{}",
        &body[..at],
        &body[at + MENU.len()..]
    )
}

fn render_scene(scene: Scene) -> String {
    let mut dom = VirtualDom::new_with_props(Preview, PreviewProps { scene });
    dom.rebuild_in_place();
    let body = dioxus_ssr::render(&dom);
    // The menu state lives in a signal the static render cannot click, so force the
    // selected row's menu (the second row) open.
    let body = if scene == Scene::MainMenuOpen {
        open_second_menu(&body)
    } else if scene == Scene::AddReviewSubtitles {
        // The picker state lives in the browser, so open it in the markup.
        body.replace(
            "<details class=\"multi-pick\"",
            "<details class=\"multi-pick\" open=\"\"",
        )
    } else {
        body
    };
    let theme = if scene.is_light() {
        Theme::Light
    } else {
        Theme::Dark
    };
    format!(
        "<!DOCTYPE html><html data-theme=\"{}\"><head><meta charset=\"utf-8\"><style>{STYLESHEET}</style><style>*{{animation:none!important}}</style></head><body>{body}</body></html>",
        theme.as_str()
    )
}

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| DEFAULT_OUT_DIR.to_owned()),
    );
    std::fs::create_dir_all(&out_dir)?;
    for (name, scene) in SCENES {
        let path = out_dir.join(format!("{name}.html"));
        std::fs::write(&path, render_scene(scene))?;
        println!("{}", path.display());
    }
    Ok(())
}
