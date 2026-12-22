//! What a magnet link or a `.torrent` file says, read without any network request.

use librqbit::{torrent_from_bytes, Magnet};

use super::types::{MagnetInfo, TorrentFile, TorrentMeta};
use crate::engine::EngineError;

impl TorrentMeta {
    /// Returns the total size in bytes of the files at these indexes.
    #[must_use]
    pub fn size_of(&self, indexes: &[usize]) -> u64 {
        self.files
            .iter()
            .filter(|file| indexes.contains(&file.index))
            .map(|file| file.size)
            .sum()
    }
}

/// Reads the info hash and display name of a magnet link.
///
/// # Errors
///
/// Returns `EngineError::Torrent` when the link is invalid or has no `BitTorrent` v1 info hash.
pub fn parse_magnet(link: &str) -> Result<MagnetInfo, EngineError> {
    let magnet = Magnet::parse(link.trim())
        .map_err(|error| EngineError::Torrent(format!("not a valid magnet link: {error}")))?;
    let info_hash = magnet.as_id20().ok_or_else(|| {
        EngineError::Torrent("the magnet link has no BitTorrent v1 info hash".to_owned())
    })?;
    Ok(MagnetInfo {
        info_hash: info_hash.as_string(),
        display_name: magnet.name,
    })
}

/// Reads the name, files and info hash of a `.torrent` file.
///
/// # Errors
///
/// Returns `EngineError::Torrent` when the bytes are not a valid torrent.
pub fn parse_torrent_bytes(bytes: &[u8]) -> Result<TorrentMeta, EngineError> {
    let invalid =
        |detail: String| EngineError::Torrent(format!("not a valid .torrent file: {detail}"));
    let torrent = torrent_from_bytes(bytes).map_err(|error| invalid(error.to_string()))?;
    let info_hash = torrent.info_hash.as_string();
    let info = torrent
        .info
        .data
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    let files: Vec<TorrentFile> = info
        .iter_file_details()
        .enumerate()
        .map(|(index, details)| TorrentFile {
            index,
            path: details.filename.to_string(),
            size: details.len,
        })
        .collect();
    Ok(TorrentMeta {
        name: info.name_or_else(|| info_hash.clone()).into_owned(),
        total_bytes: files.iter().map(|file| file.size).sum(),
        info_hash,
        files,
        bytes: bytes.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two files, made by hand: `a.txt` has 5 bytes and `dir/b.bin` has 11.
    /// The piece hash is not a real hash, because parsing does not check data.
    const MULTI_FILE: &[u8] = include_bytes!("fixtures/multi.torrent");
    /// One file: `solo.txt`, 3 bytes.
    const SINGLE_FILE: &[u8] = include_bytes!("fixtures/single.torrent");

    #[test]
    fn a_magnet_link_gives_its_hash_and_name() {
        let info = parse_magnet(
            "magnet:?xt=urn:btih:0123456789ABCDEF0123456789ABCDEF01234567&dn=My+Movie&tr=udp%3A%2F%2Fx",
        )
        .expect("magnet");

        assert_eq!(info.info_hash, "0123456789abcdef0123456789abcdef01234567");
        assert_eq!(info.display_name.as_deref(), Some("My Movie"));
    }

    #[test]
    fn a_magnet_link_without_a_name_has_none() {
        let info = parse_magnet("  magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567  ")
            .expect("magnet");
        assert_eq!(info.display_name, None);
    }

    #[test]
    fn bad_magnet_links_are_refused() {
        for link in ["magnet:?dn=x", "magnet:?xt=urn:btih:zz", "https://a/b", ""] {
            assert!(
                matches!(parse_magnet(link), Err(EngineError::Torrent(_))),
                "{link}"
            );
        }
    }

    #[test]
    fn a_multi_file_torrent_lists_its_files_in_order() {
        let meta = parse_torrent_bytes(MULTI_FILE).expect("parse");

        assert_eq!(meta.name, "pack");
        assert_eq!(meta.total_bytes, 16);
        assert_eq!(meta.info_hash.len(), 40);
        let files: Vec<(usize, String, u64)> = meta
            .files
            .iter()
            .map(|f| (f.index, f.path.replace('\\', "/"), f.size))
            .collect();
        assert_eq!(
            files,
            [(0, "a.txt".to_owned(), 5), (1, "dir/b.bin".to_owned(), 11)]
        );
        assert_eq!(meta.bytes, MULTI_FILE);
    }

    #[test]
    fn a_single_file_torrent_has_one_file_named_like_the_torrent() {
        let meta = parse_torrent_bytes(SINGLE_FILE).expect("parse");

        assert_eq!(meta.name, "solo.txt");
        assert_eq!(meta.files.len(), 1);
        assert_eq!(meta.files[0].path, "solo.txt");
        assert_eq!(meta.total_bytes, 3);
    }

    #[test]
    fn the_size_of_a_selection_adds_only_the_chosen_files() {
        let meta = parse_torrent_bytes(MULTI_FILE).expect("parse");

        assert_eq!(meta.size_of(&[0, 1]), 16);
        assert_eq!(meta.size_of(&[1]), 11);
        assert_eq!(meta.size_of(&[]), 0);
        assert_eq!(meta.size_of(&[7]), 0);
    }

    #[test]
    fn text_that_is_not_a_torrent_is_refused() {
        for bytes in [&b""[..], b"hello", b"d4:infod4:name1:xee"] {
            assert!(matches!(
                parse_torrent_bytes(bytes),
                Err(EngineError::Torrent(_))
            ));
        }
    }
}
