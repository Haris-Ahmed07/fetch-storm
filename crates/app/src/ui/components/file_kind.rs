//! The kind of file a download is, for the icon tile on each row.

use fetchstorm_core::category::Category;
use fetchstorm_core::model::Download;

use super::icon::{APP, ARCHIVE, DOCUMENT, FILE, MUSIC, TORRENT, VIDEO};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Video,
    Archive,
    Document,
    Music,
    Torrent,
    App,
    Other,
}

impl FileKind {
    /// Reuses the sidebar categories, so a row and its category never disagree.
    pub fn of(download: &Download) -> Self {
        match Category::of(download) {
            Category::Video => FileKind::Video,
            Category::Software => FileKind::App,
            Category::Documents => FileKind::Document,
            Category::Music => FileKind::Music,
            Category::Archives => FileKind::Archive,
            Category::Torrents => FileKind::Torrent,
            Category::Other => FileKind::Other,
        }
    }

    /// The icon path of this kind of file.
    pub fn icon(self) -> &'static str {
        match self {
            FileKind::Video => VIDEO,
            FileKind::Archive => ARCHIVE,
            FileKind::Document => DOCUMENT,
            FileKind::Music => MUSIC,
            FileKind::Torrent => TORRENT,
            FileKind::App => APP,
            FileKind::Other => FILE,
        }
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::{Engine, Status};

    use super::*;
    use crate::ui::test_support::sample_download;

    fn kind_of(file_name: &str, engine: Engine) -> FileKind {
        FileKind::of(&Download {
            file_name: file_name.to_owned(),
            engine,
            ..sample_download(Status::Queued)
        })
    }

    #[test]
    fn extensions_map_to_their_kind() {
        let cases = [
            ("movie.mkv", FileKind::Video),
            ("backup.tar.GZ", FileKind::Archive),
            ("a.zip", FileKind::Archive),
            ("paper.pdf", FileKind::Document),
            ("song.flac", FileKind::Music),
            ("setup.exe", FileKind::App),
            ("ubuntu.iso", FileKind::App),
            ("data.bin", FileKind::Other),
            ("noextension", FileKind::Other),
        ];
        for (name, kind) in cases {
            assert_eq!(kind_of(name, Engine::Http), kind, "{name}");
        }
    }

    #[test]
    fn the_engine_wins_over_the_extension() {
        assert_eq!(kind_of("pack.zip", Engine::Torrent), FileKind::Torrent);
        assert_eq!(kind_of("clip.mp3", Engine::Video), FileKind::Video);
    }
}
