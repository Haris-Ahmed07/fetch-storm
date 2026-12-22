//! The category of a download. The sidebar filters by it, and the "sort downloads
//! into folders" setting names the sub-folder after it.

use std::path::{Path, PathBuf};

use crate::model::{Download, Engine, VideoOptions};

const SOFTWARE: [&str; 8] = ["exe", "msi", "deb", "rpm", "appimage", "dmg", "apk", "iso"];
const DOCUMENTS: [&str; 11] = [
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "epub", "odt", "rtf",
];
const MUSIC: [&str; 6] = ["mp3", "flac", "wav", "m4a", "ogg", "aac"];
const VIDEO: [&str; 5] = ["mp4", "mkv", "webm", "avi", "mov"];
const ARCHIVES: [&str; 8] = ["zip", "rar", "7z", "tar", "gz", "xz", "bz2", "tgz"];

/// A download category. Every download is in exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Video files and every video-engine download.
    Video,
    /// Installers and disk images.
    Software,
    /// Office files, PDFs, text and e-books.
    Documents,
    /// Audio files.
    Music,
    /// Compressed archives.
    Archives,
    /// Every torrent-engine download.
    Torrents,
    /// Anything that no other category claims.
    Other,
}

impl Category {
    /// Every category, in the order the sidebar shows them.
    pub const ALL: [Category; 7] = [
        Category::Video,
        Category::Software,
        Category::Documents,
        Category::Music,
        Category::Archives,
        Category::Torrents,
        Category::Other,
    ];

    /// Returns the name shown in the sidebar. It is also the name of the sorted folder.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Category::Video => "Video",
            Category::Software => "Software",
            Category::Documents => "Documents",
            Category::Music => "Music",
            Category::Archives => "Archives",
            Category::Torrents => "Torrents",
            Category::Other => "Other",
        }
    }

    /// Returns the category of a stored download.
    ///
    /// The engine decides first, since a torrent or a yt-dlp job says more than a name.
    /// Everything else goes by the file extension.
    #[must_use]
    pub fn of(download: &Download) -> Self {
        Self::classify(download.engine, &download.file_name)
    }

    /// Returns the category of a download that is not stored yet.
    ///
    /// It differs from [`Category::of`] in one case: a video job that makes MP3
    /// files is music, not video.
    #[must_use]
    pub fn of_new(engine: Engine, file_name: &str, video: Option<&VideoOptions>) -> Self {
        match video {
            Some(VideoOptions::Mp3 { .. }) => Category::Music,
            _ => Self::classify(engine, file_name),
        }
    }

    /// Returns the folder for this category inside the download folder `base`.
    #[must_use]
    pub fn folder_in(self, base: &Path) -> PathBuf {
        base.join(self.label())
    }

    /// Returns `true` when the download belongs to this category.
    #[must_use]
    pub fn matches(self, download: &Download) -> bool {
        Self::of(download) == self
    }

    /// Classifies by engine first, then by file extension.
    fn classify(engine: Engine, file_name: &str) -> Self {
        match engine {
            Engine::Torrent => Category::Torrents,
            Engine::Video => Category::Video,
            Engine::Http => by_extension(file_name),
        }
    }
}

/// Classifies a file name by its last extension, ignoring case.
fn by_extension(file_name: &str) -> Category {
    let Some((_, extension)) = file_name.rsplit_once('.') else {
        return Category::Other;
    };
    let extension = extension.to_ascii_lowercase();
    let is = |list: &[&str]| list.contains(&extension.as_str());
    if is(&VIDEO) {
        Category::Video
    } else if is(&SOFTWARE) {
        Category::Software
    } else if is(&DOCUMENTS) {
        Category::Documents
    } else if is(&MUSIC) {
        Category::Music
    } else if is(&ARCHIVES) {
        Category::Archives
    } else {
        Category::Other
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::{Priority, Status};

    fn named(file_name: &str, engine: Engine) -> Download {
        Download {
            id: 1,
            url: "https://example.com/f".to_owned(),
            file_name: file_name.to_owned(),
            save_dir: PathBuf::from("/tmp"),
            total_bytes: None,
            downloaded_bytes: 0,
            status: Status::Queued,
            priority: Priority::Normal,
            engine,
            video: None,
            torrent: None,
            created_at: 1,
            checksum: None,
            checksum_verified: false,
            active_secs: 0,
            error: None,
        }
    }

    fn category_of(file_name: &str) -> Category {
        Category::of(&named(file_name, Engine::Http))
    }

    #[test]
    fn extensions_map_to_their_category() {
        assert_eq!(category_of("movie.mp4"), Category::Video);
        for name in ["a.mkv", "a.webm", "a.avi", "a.mov"] {
            assert_eq!(category_of(name), Category::Video, "{name}");
        }
        for name in [
            "a.exe",
            "a.msi",
            "a.deb",
            "a.rpm",
            "a.AppImage",
            "a.dmg",
            "a.apk",
            "a.iso",
        ] {
            assert_eq!(category_of(name), Category::Software, "{name}");
        }
        for name in [
            "a.pdf", "a.doc", "a.docx", "a.xls", "a.xlsx", "a.ppt", "a.pptx", "a.txt", "a.epub",
        ] {
            assert_eq!(category_of(name), Category::Documents, "{name}");
        }
        for name in ["a.mp3", "a.flac", "a.wav", "a.m4a", "a.ogg", "a.aac"] {
            assert_eq!(category_of(name), Category::Music, "{name}");
        }
        for name in [
            "a.zip", "a.rar", "a.7z", "a.tar", "a.gz", "a.xz", "a.bz2", "a.tgz",
        ] {
            assert_eq!(category_of(name), Category::Archives, "{name}");
        }
    }

    #[test]
    fn the_extension_is_read_without_regard_to_case_and_from_the_last_dot() {
        assert_eq!(category_of("REPORT.PDF"), Category::Documents);
        assert_eq!(category_of("backup.tar.deb"), Category::Software);
        assert_eq!(category_of("song.final.MP3"), Category::Music);
        assert_eq!(category_of("backup.tar.GZ"), Category::Archives);
    }

    #[test]
    fn unknown_or_missing_extensions_are_other() {
        for name in ["a.bin", "noextension", "trailing.", ".hidden", ""] {
            assert_eq!(category_of(name), Category::Other, "{name}");
        }
    }

    #[test]
    fn the_engine_wins_over_the_extension() {
        assert_eq!(
            Category::of(&named("pack.zip", Engine::Torrent)),
            Category::Torrents
        );
        assert_eq!(
            Category::of(&named("movie.mp4", Engine::Torrent)),
            Category::Torrents
        );
        assert_eq!(
            Category::of(&named("clip.mp3", Engine::Video)),
            Category::Video
        );
    }

    #[test]
    fn a_new_download_picks_its_folder_category() {
        let mp4 = VideoOptions::Mp4 {
            max_height: None,
            subtitles: None,
            audio: crate::model::AudioChoice::Default,
        };
        let mp3 = VideoOptions::Mp3 { audio_kbps: 192 };
        let of = |engine, name, video: Option<&VideoOptions>| Category::of_new(engine, name, video);
        assert_eq!(of(Engine::Http, "a.zip", None), Category::Archives);
        assert_eq!(of(Engine::Http, "a.exe", None), Category::Software);
        assert_eq!(of(Engine::Http, "a.bin", None), Category::Other);
        assert_eq!(of(Engine::Torrent, "pack", None), Category::Torrents);
        assert_eq!(of(Engine::Video, "v.mp4", Some(&mp4)), Category::Video);
        // The planned name of an MP3 job ends in .mp3, but the job kind decides.
        assert_eq!(of(Engine::Video, "v.mp3", Some(&mp3)), Category::Music);
    }

    #[test]
    fn the_category_folder_sits_inside_the_download_folder() {
        let base = Path::new("/downloads");
        assert_eq!(
            Category::Music.folder_in(base),
            Path::new("/downloads/Music")
        );
        for category in Category::ALL {
            assert_eq!(
                category.folder_in(base).parent(),
                Some(base),
                "{category:?}"
            );
        }
    }

    #[test]
    fn every_download_is_in_exactly_one_category() {
        let download = named("setup.exe", Engine::Http);
        let hits = Category::ALL
            .iter()
            .filter(|c| c.matches(&download))
            .count();
        assert_eq!(hits, 1);
    }

    #[test]
    fn folder_names_are_plain_and_unique() {
        let mut names: Vec<&str> = Category::ALL.iter().map(|c| c.label()).collect();
        assert!(names
            .iter()
            .all(|name| name.chars().all(|c| c.is_ascii_alphabetic())));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Category::ALL.len());
    }
}
