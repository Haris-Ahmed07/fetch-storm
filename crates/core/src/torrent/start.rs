//! Adding a torrent to the session: output folder, speed limit and wake-up.

use std::num::NonZeroU32;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use librqbit::limits::LimitsConfig;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session, TorrentStatsState,
};

use super::engine::torrent_error;
use super::types::{TorrentJobSpec, TorrentMeta};
use crate::engine::EngineError;

/// Adds the torrent, or wakes it up when the session already knows it.
///
/// # Errors
///
/// Returns an `EngineError` when the folder name is unsafe or the session refuses the torrent.
pub(super) async fn start_torrent(
    session: &Arc<Session>,
    spec: &TorrentJobSpec,
    meta: &TorrentMeta,
    download_bps: Option<u64>,
) -> Result<Arc<ManagedTorrent>, EngineError> {
    let output_folder = output_folder(&spec.save_dir, meta)?;
    let options = AddTorrentOptions {
        only_files: Some(spec.files.clone()),
        output_folder: Some(output_folder.to_string_lossy().into_owned()),
        // Needed to continue a download or to seed files that are already on disk.
        overwrite: true,
        initial_peers: (!spec.initial_peers.is_empty()).then(|| spec.initial_peers.clone()),
        ratelimits: LimitsConfig {
            upload_bps: None,
            download_bps: download_bps.and_then(to_bps),
        },
        ..AddTorrentOptions::default()
    };
    let add = AddTorrent::from_bytes(spec.torrent_bytes.clone());
    let response = session
        .add_torrent(add, Some(options))
        .await
        .map_err(torrent_error)?;
    match response {
        AddTorrentResponse::Added(_, torrent) => Ok(torrent),
        AddTorrentResponse::AlreadyManaged(_, torrent) => {
            wake_up(session, &torrent, &spec.files).await?;
            Ok(torrent)
        }
        AddTorrentResponse::ListOnly(_) => Err(EngineError::Torrent(
            "the session only listed the torrent".to_owned(),
        )),
    }
}

/// Converts a limit to the non-zero `u32` librqbit takes. A bigger limit is no limit in practice.
fn to_bps(bytes: u64) -> Option<NonZeroU32> {
    NonZeroU32::new(u32::try_from(bytes).unwrap_or(u32::MAX))
}

/// Returns where the files go. The session writes straight into the folder it is given,
/// so a torrent with many files gets its own folder, named like the torrent.
///
/// # Errors
///
/// Returns `EngineError::UnsafeFileName` when the torrent name is not one plain folder name.
fn output_folder(save_dir: &Path, meta: &TorrentMeta) -> Result<PathBuf, EngineError> {
    if meta.files.len() < 2 {
        return Ok(save_dir.to_path_buf());
    }
    let name = Path::new(&meta.name);
    // The name comes from the network, so it must be one plain folder name.
    let mut parts = name.components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(_)), None) => Ok(save_dir.join(name)),
        _ => Err(EngineError::UnsafeFileName(meta.name.clone())),
    }
}

/// Restarts a torrent that a resume, a retry or an app restart finds paused or failed in the session.
///
/// # Errors
///
/// Returns `EngineError::Torrent` when the session cannot change the files or restart the torrent.
async fn wake_up(
    session: &Arc<Session>,
    torrent: &Arc<ManagedTorrent>,
    files: &[usize],
) -> Result<(), EngineError> {
    let wanted = files.iter().copied().collect();
    session
        .update_only_files(torrent, &wanted)
        .await
        .map_err(torrent_error)?;
    if matches!(
        torrent.stats().state,
        TorrentStatsState::Paused | TorrentStatsState::Error
    ) {
        session.unpause(torrent).await.map_err(torrent_error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::torrent::types::TorrentFile;

    fn meta_with(name: &str, file_count: usize) -> TorrentMeta {
        TorrentMeta {
            info_hash: "00".repeat(20),
            name: name.to_owned(),
            total_bytes: 0,
            files: (0..file_count)
                .map(|index| TorrentFile {
                    index,
                    path: format!("f{index}"),
                    size: 0,
                })
                .collect(),
            bytes: Vec::new(),
        }
    }

    #[test]
    fn a_speed_limit_fits_the_session_type_or_means_no_limit() {
        assert_eq!(to_bps(500_000).map(NonZeroU32::get), Some(500_000));
        assert_eq!(to_bps(u64::MAX).map(NonZeroU32::get), Some(u32::MAX));
        assert_eq!(to_bps(0), None);
    }

    #[test]
    fn many_files_go_to_a_folder_named_like_the_torrent() {
        let dir = Path::new("/downloads");

        assert_eq!(
            output_folder(dir, &meta_with("pack", 2)).expect("folder"),
            dir.join("pack")
        );
        assert_eq!(
            output_folder(dir, &meta_with("movie.mkv", 1)).expect("folder"),
            dir
        );
    }

    #[test]
    fn a_torrent_name_that_leaves_the_folder_is_refused() {
        let dir = Path::new("/downloads");
        for name in ["../x", "a/b", "/etc", ".."] {
            assert!(
                matches!(
                    output_folder(dir, &meta_with(name, 2)),
                    Err(EngineError::UnsafeFileName(_))
                ),
                "{name}"
            );
        }
    }
}
