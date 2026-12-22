//! What the add dialog shows for each checked link, and what each row turns into.

use std::path::{Path, PathBuf};

use fetchstorm_core::bridge::IncomingLinks;
use fetchstorm_core::check::LinkCheck;
use fetchstorm_core::checksum::{Checksum, ChecksumError};
use fetchstorm_core::model::{Engine, VideoOptions};
use fetchstorm_core::torrent::{selected_indexes, TorrentMeta};
use fetchstorm_core::video::{detect_engine, playlist_qualities, MediaInfo, Quality, SubtitleLang};

use super::video_choice::VideoChoice;
use crate::services::{TorrentRequest, VideoRequest};

const TORRENT_EXTENSION: &str = "torrent";

/// One link in the review list.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckRow {
    pub url: String,
    /// A guess from the link until the check ends.
    pub engine: Engine,
    /// `None` while the link is being checked.
    pub check: Option<LinkCheck>,
    pub choice: VideoChoice,
    /// One flag per file of a torrent, all on at first. Empty for other links.
    pub files: Vec<bool>,
    /// What the user typed in the checksum field. Only HTTP rows use it.
    pub checksum: String,
}

impl CheckRow {
    /// A row for a link that is still being checked.
    pub fn pending(url: String) -> Self {
        Self {
            engine: detect_engine(&url),
            url,
            check: None,
            choice: VideoChoice::for_media(None),
            files: Vec::new(),
            checksum: String::new(),
        }
    }

    /// A row for a local .torrent file. Its info is known, so it is never pending.
    pub fn from_torrent_file(path: &str, meta: TorrentMeta) -> Self {
        let mut row = Self::pending(path.to_owned());
        row.finish(LinkCheck::for_torrent(path, meta));
        row
    }

    /// Stores the result of the check and resets the choices that depend on it.
    pub fn finish(&mut self, check: LinkCheck) {
        self.engine = check.engine;
        self.choice = VideoChoice::for_media(check.media.as_ref());
        self.files = check
            .torrent
            .as_ref()
            .map_or_else(Vec::new, |meta| vec![true; meta.files.len()]);
        self.check = Some(check);
    }

    /// Whether the check of this link has not ended.
    pub fn is_pending(&self) -> bool {
        self.check.is_none()
    }

    /// The error of the check, if it failed.
    pub fn error(&self) -> Option<&str> {
        self.check.as_ref().and_then(|check| check.error.as_deref())
    }

    /// The torrent details, if the link is a torrent.
    pub fn torrent(&self) -> Option<&TorrentMeta> {
        self.check.as_ref().and_then(|check| check.torrent.as_ref())
    }

    /// The size the user will download. For a torrent that is the checked files only.
    pub fn size(&self) -> Option<u64> {
        match self.torrent() {
            Some(meta) => Some(meta.size_of(&selected_indexes(&self.files))),
            None => self.check.as_ref().and_then(|check| check.size),
        }
    }

    /// Whether the row takes a checksum: only a checked HTTP link does.
    pub fn takes_checksum(&self) -> bool {
        self.engine == Engine::Http && self.addable()
    }

    /// The checksum the user typed. An empty field is no checksum, and a bad one is an error.
    fn parse_checksum(&self) -> Result<Option<Checksum>, ChecksumError> {
        if self.checksum.trim().is_empty() {
            return Ok(None);
        }
        Checksum::parse(&self.checksum).map(Some)
    }

    /// The message for a checksum field that cannot be used.
    pub fn checksum_error(&self) -> Option<String> {
        if !self.takes_checksum() {
            return None;
        }
        self.parse_checksum().err().map(|error| error.to_string())
    }

    /// The video or playlist details, if the link is a video page.
    pub fn media(&self) -> Option<&MediaInfo> {
        self.check.as_ref().and_then(|check| check.media.as_ref())
    }

    /// The subtitle languages the video offers. A playlist offers none, because its
    /// entries are not read one by one.
    pub fn subtitle_langs(&self) -> &[SubtitleLang] {
        match self.media() {
            Some(MediaInfo::Video { subtitles, .. }) => subtitles,
            _ => &[],
        }
    }

    /// The audio languages of the video. A playlist lists none.
    pub fn audio_langs(&self) -> &[String] {
        match self.media() {
            Some(MediaInfo::Video { audio_langs, .. }) => audio_langs,
            _ => &[],
        }
    }

    /// The qualities the user can pick for this row.
    pub fn qualities(&self) -> Vec<Quality> {
        match self.media() {
            Some(MediaInfo::Video { qualities, .. }) => qualities.clone(),
            Some(MediaInfo::Playlist { .. }) => playlist_qualities(),
            None => Vec::new(),
        }
    }

    /// Whether the check ended without an error.
    fn addable(&self) -> bool {
        self.check
            .as_ref()
            .is_some_and(|check| check.error.is_none())
    }
}

/// The text for the add dialog when the browser sends links: one link per line.
/// The dialog still checks them like pasted links.
pub fn links_text(incoming: &IncomingLinks) -> String {
    incoming.urls.join("\n")
}

/// What the add dialog starts with after the user drops data on the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropPlan {
    /// Dropped text, one link per line. `None` if there was no usable text.
    pub links_text: Option<String>,
    /// Dropped .torrent files, opened like "Open .torrent file".
    pub torrent_files: Vec<PathBuf>,
}

/// Whether the path has a .torrent extension.
fn is_torrent_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(TORRENT_EXTENSION))
}

/// Turns dropped text and files into the start of the add dialog, or `None` if
/// there is nothing to add. Other files are ignored. A file manager also sends
/// the dropped files as `file:` lines of text, and those lines are dropped too.
pub fn plan_drop(text: Option<&str>, files: &[PathBuf]) -> Option<DropPlan> {
    let links: Vec<&str> = text
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.to_ascii_lowercase().starts_with("file:"))
        .collect();
    let torrent_files: Vec<PathBuf> = files
        .iter()
        .filter(|path| is_torrent_file(path))
        .cloned()
        .collect();
    if links.is_empty() && torrent_files.is_empty() {
        return None;
    }
    Some(DropPlan {
        links_text: (!links.is_empty()).then(|| links.join("\n")),
        torrent_files,
    })
}

/// One download to create.
#[derive(Debug, Clone, PartialEq)]
pub enum AddItem {
    Http {
        url: String,
        checksum: Option<Checksum>,
    },
    Video(VideoRequest),
    Torrent(TorrentRequest),
}

/// The downloads the rows turn into, each with the index of its row. A playlist
/// gives one item for every checked entry, all with the same options.
pub fn items(rows: &[CheckRow]) -> Vec<(usize, AddItem)> {
    let mut list = Vec::new();
    for (index, row) in rows.iter().enumerate().filter(|(_, row)| row.addable()) {
        let options = row.choice.options();
        match (row.engine, row.media()) {
            (Engine::Http, _) => list.push((
                index,
                AddItem::Http {
                    url: row.url.clone(),
                    // A bad checksum blocks the add button, so it never gets here.
                    checksum: row.parse_checksum().ok().flatten(),
                },
            )),
            (
                Engine::Video,
                Some(MediaInfo::Video {
                    title, qualities, ..
                }),
            ) => {
                let size = match &options {
                    VideoOptions::Mp4 {
                        max_height: Some(h),
                        ..
                    } => qualities
                        .iter()
                        .find(|quality| quality.height == *h)
                        .and_then(|quality| quality.size),
                    _ => None,
                };
                list.push((
                    index,
                    AddItem::Video(VideoRequest {
                        url: row.url.clone(),
                        title: title.clone(),
                        size,
                        options,
                    }),
                ));
            }
            (Engine::Video, Some(MediaInfo::Playlist { entries, .. })) => {
                let picked = entries
                    .iter()
                    .zip(&row.choice.picked)
                    .filter(|(_, &on)| on)
                    .map(|(entry, _)| entry);
                for entry in picked {
                    list.push((
                        index,
                        AddItem::Video(VideoRequest {
                            url: entry.url.clone(),
                            title: entry.title.clone(),
                            size: None,
                            options: options.clone(),
                        }),
                    ));
                }
            }
            (Engine::Torrent, _) => {
                let (Some(meta), files) = (row.torrent(), selected_indexes(&row.files)) else {
                    continue;
                };
                // A torrent with no checked file has nothing to download.
                if !files.is_empty() {
                    list.push((
                        index,
                        AddItem::Torrent(TorrentRequest {
                            source: row.url.clone(),
                            meta: meta.clone(),
                            files,
                        }),
                    ));
                }
            }
            _ => {}
        }
    }
    list
}

/// After an add attempt, keep the rows that were not tried and the rows that failed.
/// A failed row gets its error text, so it cannot be added twice by mistake.
pub fn remove_added(rows: &mut Vec<CheckRow>, tried: &[usize], failures: &[(usize, String)]) {
    let mut index = 0;
    rows.retain_mut(|row| {
        let failure = failures.iter().find(|(at, _)| *at == index);
        let keep = failure.is_some() || !tried.contains(&index);
        if let (Some((_, message)), Some(check)) = (failure, row.check.as_mut()) {
            check.error = Some(message.clone());
        }
        index += 1;
        keep
    });
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::{AudioChoice, SubtitleChoice, SubtitleTrack};
    use fetchstorm_core::torrent::parse_torrent_bytes;
    use fetchstorm_core::video::PlaylistEntry;

    use super::super::video_choice::MKV_HINT;

    use super::*;

    fn checked(url: &str, engine: Engine, media: Option<MediaInfo>) -> CheckRow {
        let mut row = CheckRow::pending(url.to_owned());
        row.finish(LinkCheck {
            url: url.to_owned(),
            engine,
            title: Some("t".to_owned()),
            size: None,
            resumable: None,
            speed: None,
            media,
            torrent: None,
            error: None,
        });
        row
    }

    const PACK: &[u8] = include_bytes!("../../../core/src/torrent/fixtures/multi.torrent");

    fn pack_meta() -> TorrentMeta {
        parse_torrent_bytes(PACK).expect("fixture torrent")
    }

    /// A torrent row, as it looks after the check loaded its info.
    fn torrent_row(url: &str) -> CheckRow {
        let mut row = CheckRow::pending(url.to_owned());
        row.finish(LinkCheck::for_torrent(url, pack_meta()));
        row
    }

    fn video(heights: &[(u32, Option<u64>)]) -> MediaInfo {
        MediaInfo::Video {
            title: "Film".to_owned(),
            qualities: heights
                .iter()
                .map(|&(height, size)| Quality { height, size })
                .collect(),
            subtitles: vec![lang("en", "English", false), lang("de", "German", true)],
            audio_langs: vec!["en".to_owned(), "hi".to_owned()],
        }
    }

    fn lang(code: &str, name: &str, auto: bool) -> SubtitleLang {
        SubtitleLang {
            code: code.to_owned(),
            name: name.to_owned(),
            auto,
        }
    }

    fn playlist() -> MediaInfo {
        let entry = |n: u32| PlaylistEntry {
            url: format!("https://youtu.be/{n}"),
            title: format!("Entry {n}"),
        };
        MediaInfo::Playlist {
            title: "List".to_owned(),
            entries: vec![entry(1), entry(2), entry(3)],
        }
    }

    #[test]
    fn a_video_row_defaults_to_mp4_at_the_best_height_up_to_1080() {
        let row = checked(
            "https://youtu.be/a",
            Engine::Video,
            Some(video(&[(2160, None), (1080, Some(500)), (720, None)])),
        );

        assert_eq!(
            row.choice.options(),
            VideoOptions::Mp4 {
                max_height: Some(1080),
                subtitles: None,
                audio: AudioChoice::Default,
            }
        );
        let list = items(&[row]);
        assert_eq!(list.len(), 1);
        let (index, AddItem::Video(request)) = &list[0] else {
            panic!("expected a video item");
        };
        assert_eq!(*index, 0);
        assert_eq!(request.size, Some(500));
        assert_eq!(request.title, "Film");
    }

    #[test]
    fn picked_subtitle_languages_go_into_the_video_options() {
        let mut row = checked(
            "https://youtu.be/a",
            Engine::Video,
            Some(video(&[(720, None)])),
        );
        assert_eq!(row.subtitle_langs().len(), 2);
        // Embedding is on from the start, and it alone changes nothing.
        assert!(row.choice.embed_subs);
        assert!(matches!(
            row.choice.options(),
            VideoOptions::Mp4 {
                subtitles: None,
                ..
            }
        ));

        row.choice.toggle_subtitle(&lang("de", "German", true));
        row.choice.toggle_subtitle(&lang("en", "English", false));
        let VideoOptions::Mp4 { subtitles, .. } = row.choice.options() else {
            panic!("expected MP4");
        };
        let tracks = vec![
            SubtitleTrack::new("de", true).expect("de"),
            SubtitleTrack::new("en", false).expect("en"),
        ];
        assert_eq!(subtitles, SubtitleChoice::new(tracks, true));

        // Picking a language again removes it.
        row.choice.toggle_subtitle(&lang("de", "German", true));
        assert!(!row.choice.has_subtitle(&lang("de", "German", true)));
        assert!(row.choice.has_subtitle(&lang("en", "English", false)));

        // MP3 never carries subtitles.
        row.choice.audio_only = true;
        assert_eq!(row.choice.options(), VideoOptions::Mp3 { audio_kbps: 192 });
    }

    #[test]
    fn the_audio_picks_go_into_the_video_options() {
        let mut row = checked(
            "https://youtu.be/a",
            Engine::Video,
            Some(video(&[(720, None)])),
        );
        assert_eq!(row.audio_langs(), ["en", "hi"]);
        let audio = |row: &CheckRow| match row.choice.options() {
            VideoOptions::Mp4 { audio, .. } => audio,
            VideoOptions::Mp3 { .. } => panic!("expected MP4"),
        };
        assert_eq!(audio(&row), AudioChoice::Default);

        row.choice.audio_lang = Some("hi".to_owned());
        assert_eq!(audio(&row), AudioChoice::language("hi").expect("hi"));
        // All tracks win over a language.
        row.choice.all_audio = true;
        let langs = ["en".to_owned(), "hi".to_owned()];
        assert_eq!(audio(&row), AudioChoice::all_tracks(&langs));
        // An unsafe code never reaches the options.
        row.choice.all_audio = false;
        row.choice.audio_lang = Some("hi,--exec".to_owned());
        assert_eq!(audio(&row), AudioChoice::Default);
    }

    #[test]
    fn the_mkv_hint_shows_only_when_the_file_becomes_mkv() {
        let mut row = checked(
            "https://youtu.be/a",
            Engine::Video,
            Some(video(&[(720, None)])),
        );
        assert_eq!(row.choice.container_hint(), None);
        row.choice.toggle_subtitle(&lang("en", "English", false));
        assert_eq!(row.choice.container_hint(), Some(MKV_HINT));
        row.choice.embed_subs = false;
        assert_eq!(row.choice.container_hint(), None);
        row.choice.all_audio = true;
        assert_eq!(row.choice.container_hint(), Some(MKV_HINT));
        row.choice.audio_only = true;
        assert_eq!(row.choice.container_hint(), None);
    }

    #[test]
    fn a_playlist_offers_no_subtitles() {
        let row = checked("https://youtu.be/list", Engine::Video, Some(playlist()));
        assert!(row.subtitle_langs().is_empty());
    }

    #[test]
    fn mp3_uses_the_bitrate_and_has_no_size() {
        let mut row = checked(
            "https://youtu.be/a",
            Engine::Video,
            Some(video(&[(1080, Some(500))])),
        );
        assert_eq!(row.choice.audio_kbps, 192);
        row.choice.audio_only = true;
        row.choice.audio_kbps = 320;

        let list = items(&[row]);

        let (_, AddItem::Video(request)) = &list[0] else {
            panic!("expected a video item");
        };
        assert_eq!(request.options, VideoOptions::Mp3 { audio_kbps: 320 });
        assert_eq!(request.size, None);
    }

    #[test]
    fn each_checked_playlist_entry_becomes_a_row_with_the_same_options() {
        let mut row = checked("https://youtu.be/list", Engine::Video, Some(playlist()));
        assert!(row.choice.all_picked());
        assert_eq!(row.choice.picked.len(), 3);
        row.choice.picked[1] = false;
        row.choice.height = Some(720);

        let list = items(&[row.clone()]);

        let found: Vec<(&str, VideoOptions)> = list
            .iter()
            .map(|(_, item)| match item {
                AddItem::Video(r) => (r.title.as_str(), r.options.clone()),
                AddItem::Http { .. } | AddItem::Torrent(_) => panic!("expected video items"),
            })
            .collect();
        let options = VideoOptions::Mp4 {
            max_height: Some(720),
            subtitles: None,
            audio: AudioChoice::Default,
        };
        assert_eq!(found, [("Entry 1", options.clone()), ("Entry 3", options)]);
        assert!(!row.choice.all_picked());

        row.choice.set_all(true);
        assert!(row.choice.all_picked());
        row.choice.set_all(false);
        assert!(items(&[row]).is_empty());
    }

    #[test]
    fn failed_pending_and_torrent_rows_are_not_added() {
        let mut failed = checked("https://example.com/a", Engine::Http, None);
        failed.check.as_mut().expect("check").error = Some("server replied with status 404".into());
        let pending = CheckRow::pending("https://example.com/b".to_owned());
        let mut torrent = checked("magnet:?xt=urn:btih:abc", Engine::Torrent, None);
        torrent.check.as_mut().expect("check").error = Some("no peers found".into());
        let good = checked("https://example.com/c", Engine::Http, None);

        let list = items(&[failed, pending, torrent, good]);

        assert_eq!(
            list,
            [(
                3,
                AddItem::Http {
                    url: "https://example.com/c".to_owned(),
                    checksum: None,
                }
            )]
        );
    }

    const SHA256_OF_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn a_typed_checksum_goes_with_its_http_item() {
        let mut row = checked("https://example.com/a.iso", Engine::Http, None);
        row.checksum = format!("  SHA256:{}  ", SHA256_OF_ABC.to_uppercase());

        assert_eq!(row.checksum_error(), None);
        let list = items(&[row]);
        let [(0, AddItem::Http { checksum, .. })] = list.as_slice() else {
            panic!("expected one http item");
        };
        let checksum = checksum.as_ref().expect("checksum");
        assert_eq!(checksum.to_string(), format!("sha256:{SHA256_OF_ABC}"));
    }

    #[test]
    fn a_bare_hex_checksum_is_typed_by_its_length() {
        let mut row = checked("https://example.com/a.iso", Engine::Http, None);
        row.checksum = SHA256_OF_ABC.to_owned();

        let checksum = row.parse_checksum().expect("valid").expect("some");

        assert_eq!(checksum.kind().name(), "sha256");
    }

    #[test]
    fn an_empty_checksum_field_is_fine_and_a_bad_one_has_an_error() {
        let mut row = checked("https://example.com/a.iso", Engine::Http, None);
        assert_eq!(row.checksum_error(), None);
        row.checksum = "   ".to_owned();
        assert_eq!(row.checksum_error(), None);

        for bad in ["xyz", "sha256:abc", "crc32:12345678", "abcd"] {
            row.checksum = bad.to_owned();
            assert!(row.checksum_error().is_some(), "{bad}");
        }
    }

    #[test]
    fn only_checked_http_rows_take_a_checksum() {
        let mut video = checked(
            "https://youtu.be/a",
            Engine::Video,
            Some(video(&[(720, None)])),
        );
        video.checksum = "not a checksum".to_owned();
        let pending = CheckRow::pending("https://example.com/a".to_owned());

        assert!(!video.takes_checksum());
        assert_eq!(video.checksum_error(), None);
        assert!(!pending.takes_checksum());
        assert!(checked("https://example.com/a", Engine::Http, None).takes_checksum());
    }

    #[test]
    fn a_magnet_link_becomes_a_torrent_item_with_every_file_checked() {
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
        let mut row = CheckRow::pending(magnet.to_owned());
        assert!(row.is_pending());
        assert_eq!(row.engine, Engine::Torrent);
        assert!(items(&[row.clone()]).is_empty());

        row.finish(LinkCheck::for_torrent(magnet, pack_meta()));

        assert_eq!(row.files, [true, true]);
        assert_eq!(row.size(), Some(16));
        let list = items(&[row]);
        let [(0, AddItem::Torrent(request))] = list.as_slice() else {
            panic!("expected one torrent item, got {list:?}");
        };
        assert_eq!(request.source, magnet);
        assert_eq!(request.files, [0, 1]);
        assert_eq!(request.meta.name, "pack");
    }

    #[test]
    fn a_torrent_url_becomes_a_torrent_item_too() {
        let url = "https://example.com/pack.torrent";
        assert_eq!(CheckRow::pending(url.to_owned()).engine, Engine::Torrent);

        let list = items(&[torrent_row(url)]);

        let [(0, AddItem::Torrent(request))] = list.as_slice() else {
            panic!("expected one torrent item");
        };
        assert_eq!(request.source, url);
        assert_eq!(request.meta.bytes, PACK);
    }

    #[test]
    fn a_local_torrent_file_is_ready_at_once() {
        let row = CheckRow::from_torrent_file("/home/me/pack.torrent", pack_meta());

        assert!(!row.is_pending());
        assert_eq!(row.engine, Engine::Torrent);
        assert_eq!(row.error(), None);
        let list = items(&[row]);
        let [(0, AddItem::Torrent(request))] = list.as_slice() else {
            panic!("expected one torrent item");
        };
        assert_eq!(request.source, "/home/me/pack.torrent");
    }

    #[test]
    fn unchecked_torrent_files_leave_the_item_and_its_size() {
        let mut row = torrent_row("magnet:?xt=urn:btih:abc");
        let first = pack_meta().files[0].size;

        row.files[1] = false;

        assert_eq!(row.size(), Some(first));
        let list = items(&[row.clone()]);
        let [(_, AddItem::Torrent(request))] = list.as_slice() else {
            panic!("expected one torrent item");
        };
        assert_eq!(request.files, [0]);

        row.files[0] = false;
        assert!(items(&[row]).is_empty());
    }

    #[test]
    fn links_from_the_browser_fill_the_dialog_as_pending_rows() {
        let incoming = IncomingLinks {
            urls: vec![
                "https://example.com/a.zip".to_owned(),
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".to_owned(),
                "https://example.com/b.torrent".to_owned(),
            ],
            referrer: Some("https://example.com/page".to_owned()),
        };

        let text = links_text(&incoming);

        // The dialog runs the same parse and check steps as for pasted links.
        let links = fetchstorm_core::check::parse_links(&text);
        assert_eq!(links, incoming.urls);
        let rows: Vec<CheckRow> = links.into_iter().map(CheckRow::pending).collect();
        let engines: Vec<Engine> = rows.iter().map(|row| row.engine).collect();
        assert_eq!(engines, [Engine::Http, Engine::Torrent, Engine::Torrent]);
        assert!(rows.iter().all(CheckRow::is_pending));
    }

    #[test]
    fn dropped_text_becomes_links_for_the_dialog() {
        let plan =
            plan_drop(Some("  https://a.com/x \n\nmagnet:?xt=urn:btih:abc\n"), &[]).expect("plan");
        assert_eq!(
            plan.links_text.as_deref(),
            Some("https://a.com/x\nmagnet:?xt=urn:btih:abc")
        );
        assert!(plan.torrent_files.is_empty());
    }

    #[test]
    fn a_dropped_torrent_file_is_opened_and_other_files_are_ignored() {
        let files = [
            PathBuf::from("/tmp/a.TORRENT"),
            PathBuf::from("/tmp/notes.txt"),
            PathBuf::from("/tmp/b.torrent"),
        ];
        let plan = plan_drop(None, &files).expect("plan");
        assert_eq!(plan.links_text, None);
        assert_eq!(
            plan.torrent_files,
            [
                PathBuf::from("/tmp/a.TORRENT"),
                PathBuf::from("/tmp/b.torrent")
            ]
        );
    }

    #[test]
    fn file_lines_from_a_file_manager_are_not_links() {
        let plan = plan_drop(
            Some("file:///tmp/a.torrent"),
            &[PathBuf::from("/tmp/a.torrent")],
        )
        .expect("plan");
        assert_eq!(plan.links_text, None);
        assert_eq!(plan.torrent_files.len(), 1);
    }

    #[test]
    fn a_drop_with_nothing_usable_has_no_plan() {
        assert_eq!(plan_drop(None, &[]), None);
        assert_eq!(plan_drop(Some("  \n "), &[]), None);
        assert_eq!(plan_drop(None, &[PathBuf::from("/tmp/a.zip")]), None);
    }

    #[test]
    fn a_pending_row_guesses_its_engine_from_the_link() {
        assert_eq!(
            CheckRow::pending("https://youtu.be/a".to_owned()).engine,
            Engine::Video
        );
        assert_eq!(
            CheckRow::pending("https://example.com/a".to_owned()).engine,
            Engine::Http
        );
        assert!(CheckRow::pending("magnet:?x".to_owned()).is_pending());
    }

    #[test]
    fn only_untried_and_failed_rows_stay_after_an_add() {
        let rows: Vec<CheckRow> = (0..4)
            .map(|n| checked(&format!("https://example.com/{n}"), Engine::Http, None))
            .collect();
        let mut left = rows;

        // Row 0 was added, row 1 failed, row 2 was not tried (it had an error), row 3 was added.
        remove_added(&mut left, &[0, 1, 3], &[(1, "disk full".to_owned())]);

        let urls: Vec<&str> = left.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(urls, ["https://example.com/1", "https://example.com/2"]);
        assert_eq!(left[0].error(), Some("disk full"));
        assert_eq!(left[1].error(), None);
    }
}
