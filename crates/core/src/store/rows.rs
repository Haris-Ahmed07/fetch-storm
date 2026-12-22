//! Conversions between database rows and the model types.

use std::path::PathBuf;

use rusqlite::Row;

use super::constants::{VIDEO_FORMAT_MP3, VIDEO_FORMAT_MP4};
use super::sql::from_sql_bytes;
use super::types::{Result, StoreError};
use super::video_text::{decode_audio, decode_tracks, encode_audio, encode_tracks};
use crate::checksum::Checksum;
use crate::model::{Download, Engine, Priority, Status, SubtitleChoice, TorrentRef, VideoOptions};
use crate::torrent::decode_indexes;

/// The nullable columns that hold the video options of a row.
#[derive(Debug, Default)]
pub(super) struct VideoColumns {
    pub(super) format: Option<&'static str>,
    pub(super) max_height: Option<i64>,
    pub(super) audio_kbps: Option<i64>,
    pub(super) sub_tracks: Option<String>,
    pub(super) sub_embed: Option<bool>,
    pub(super) audio: Option<String>,
}

/// Maps the video options of a download to its nullable columns.
pub(super) fn video_columns(video: Option<&VideoOptions>) -> VideoColumns {
    match video {
        None => VideoColumns::default(),
        Some(VideoOptions::Mp4 {
            max_height,
            subtitles,
            audio,
        }) => VideoColumns {
            format: Some(VIDEO_FORMAT_MP4),
            max_height: max_height.map(i64::from),
            sub_tracks: subtitles.as_ref().map(|s| encode_tracks(s.tracks())),
            sub_embed: subtitles.as_ref().map(SubtitleChoice::embed),
            audio: encode_audio(audio),
            ..VideoColumns::default()
        },
        Some(VideoOptions::Mp3 { audio_kbps }) => VideoColumns {
            format: Some(VIDEO_FORMAT_MP3),
            audio_kbps: Some(i64::from(*audio_kbps)),
            ..VideoColumns::default()
        },
    }
}

/// Reads the video options of a row. The outer `Result` is the SQLite read, the inner one is value validation.
pub(super) fn read_video(row: &Row<'_>) -> rusqlite::Result<Result<Option<VideoOptions>>> {
    let format: Option<String> = row.get("video_format")?;
    let max_height: Option<i64> = row.get("video_max_height")?;
    let audio_kbps: Option<i64> = row.get("video_audio_kbps")?;
    let sub_tracks: Option<String> = row.get("video_sub_tracks")?;
    let sub_embed: Option<bool> = row.get("video_sub_embed")?;
    let audio: Option<String> = row.get("video_audio")?;
    let invalid =
        |column: &'static str, value: String| Ok(Err(StoreError::InvalidValue { column, value }));
    Ok(match format.as_deref() {
        None => Ok(None),
        Some(VIDEO_FORMAT_MP4) => {
            let max_height = match max_height.map(u32::try_from).transpose() {
                Ok(max_height) => max_height,
                Err(_) => return invalid("video_max_height", format!("{max_height:?}")),
            };
            // Rows with no tracks have no subtitles. Migration 9 moved the old single language here.
            let subtitles = match sub_tracks {
                None => None,
                Some(text) => {
                    let choice = decode_tracks(&text)
                        .and_then(|tracks| SubtitleChoice::new(tracks, sub_embed.unwrap_or(false)));
                    match choice {
                        Some(choice) => Some(choice),
                        None => return invalid("video_sub_tracks", text),
                    }
                }
            };
            let audio = match decode_audio(audio.as_deref()) {
                Some(audio) => audio,
                None => return invalid("video_audio", audio.unwrap_or_default()),
            };
            Ok(Some(VideoOptions::Mp4 {
                max_height,
                subtitles,
                audio,
            }))
        }
        Some(VIDEO_FORMAT_MP3) => match audio_kbps.map(u32::try_from) {
            Some(Ok(audio_kbps)) => Ok(Some(VideoOptions::Mp3 { audio_kbps })),
            _ => return invalid("video_audio_kbps", format!("{audio_kbps:?}")),
        },
        Some(other) => return invalid("video_format", other.to_owned()),
    })
}

/// Reads the torrent reference of a row. The outer `Result` is the SQLite read, the inner one is value validation.
pub(super) fn read_torrent(row: &Row<'_>) -> rusqlite::Result<Result<Option<TorrentRef>>> {
    let info_hash: Option<String> = row.get("torrent_hash")?;
    let files: Option<String> = row.get("torrent_files")?;
    Ok(match (info_hash, files) {
        (None, _) => Ok(None),
        (Some(info_hash), files) => decode_indexes(files.as_deref().unwrap_or_default())
            .map(|files| Some(TorrentRef { info_hash, files }))
            .ok_or_else(|| StoreError::InvalidValue {
                column: "torrent_files",
                value: files.unwrap_or_default(),
            }),
    })
}

/// Reads the checksum of a row. The outer `Result` is the SQLite read, the inner one is value validation.
pub(super) fn read_checksum(row: &Row<'_>) -> rusqlite::Result<Result<Option<Checksum>>> {
    let text: Option<String> = row.get("checksum")?;
    Ok(match text {
        None => Ok(None),
        Some(text) => Checksum::parse(&text)
            .map(Some)
            .map_err(|_| StoreError::InvalidValue {
                column: "checksum",
                value: text,
            }),
    })
}

/// The outer `Result` is the SQLite read, the inner one is value validation.
pub(super) fn read_download(row: &Row<'_>) -> rusqlite::Result<Result<Download>> {
    let status: String = row.get("status")?;
    let priority: String = row.get("priority")?;
    let engine: String = row.get("engine")?;
    let save_dir: String = row.get("save_dir")?;

    // Validate the enum columns first, so a damaged row is reported by column name.
    let parsed = (
        Status::parse(&status).ok_or(("status", status)),
        Priority::parse(&priority).ok_or(("priority", priority)),
        Engine::parse(&engine).ok_or(("engine", engine)),
    );
    let (status, priority, engine) = match parsed {
        (Ok(status), Ok(priority), Ok(engine)) => (status, priority, engine),
        (Err((column, value)), _, _)
        | (_, Err((column, value)), _)
        | (_, _, Err((column, value))) => {
            return Ok(Err(StoreError::InvalidValue { column, value }));
        }
    };

    // The optional parts each carry their own validation error.
    let video = match read_video(row)? {
        Ok(video) => video,
        Err(error) => return Ok(Err(error)),
    };

    let torrent = match read_torrent(row)? {
        Ok(torrent) => torrent,
        Err(error) => return Ok(Err(error)),
    };

    let checksum = match read_checksum(row)? {
        Ok(checksum) => checksum,
        Err(error) => return Ok(Err(error)),
    };

    Ok(Ok(Download {
        video,
        torrent,
        checksum,
        checksum_verified: row.get("checksum_verified")?,
        active_secs: from_sql_bytes(row.get("active_secs")?),
        id: row.get("id")?,
        url: row.get("url")?,
        file_name: row.get("file_name")?,
        save_dir: PathBuf::from(save_dir),
        total_bytes: row
            .get::<_, Option<i64>>("total_bytes")?
            .map(from_sql_bytes),
        downloaded_bytes: from_sql_bytes(row.get("downloaded_bytes")?),
        status,
        priority,
        engine,
        created_at: row.get("created_at")?,
        error: row.get("error")?,
    }))
}
