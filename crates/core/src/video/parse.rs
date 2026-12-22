//! Turning the JSON of `yt-dlp -J` into `MediaInfo`.

use std::collections::{BTreeMap, BTreeSet};

use super::constants::{FALLBACK_NAME, NOT_A_LANGUAGE};
use super::quality::qualities;
use super::types::{MediaInfo, PlaylistEntry, RawCaption, RawFormat, RawInfo, SubtitleLang};
use crate::engine::{validate_url, EngineError};
use crate::model::is_language_code;

/// Reads the JSON that `yt-dlp -J --flat-playlist` prints.
///
/// # Errors
///
/// Returns `EngineError::VideoInfo` when the JSON is invalid.
pub fn parse_info(json: &[u8]) -> Result<MediaInfo, EngineError> {
    // Read the raw JSON first, then decide between a playlist and a video.
    let raw: RawInfo =
        serde_json::from_slice(json).map_err(|error| EngineError::VideoInfo(error.to_string()))?;
    let is_playlist =
        raw.entries.is_some() || matches!(raw.kind.as_deref(), Some("playlist" | "multi_video"));
    let title = title_of(&raw);
    if is_playlist {
        let entries = raw
            .entries
            .unwrap_or_default()
            .into_iter()
            .flatten()
            .filter_map(|raw| playlist_entry(&raw))
            .collect();
        return Ok(MediaInfo::Playlist { title, entries });
    }
    let subtitles = subtitle_langs(raw.subtitles.as_ref(), false)
        .into_iter()
        .chain(subtitle_langs(raw.automatic_captions.as_ref(), true))
        .collect::<Vec<_>>();
    let formats = raw.formats.unwrap_or_default();
    Ok(MediaInfo::Video {
        title,
        qualities: qualities(&formats),
        audio_langs: audio_langs(&formats),
        subtitles: without_repeated_autos(subtitles),
    })
}

/// Lists the language codes of the audio formats, sorted and without repeats. Unsafe codes are dropped.
fn audio_langs(formats: &[RawFormat]) -> Vec<String> {
    let langs: BTreeSet<&str> = formats
        .iter()
        .filter(|format| format.has_audio())
        .filter_map(|format| format.language.as_deref())
        .filter(|code| is_language_code(code))
        .collect();
    langs.into_iter().map(str::to_owned).collect()
}

/// Lists the usable languages of one caption map.
fn subtitle_langs(
    captions: Option<&BTreeMap<String, Vec<RawCaption>>>,
    auto: bool,
) -> Vec<SubtitleLang> {
    captions
        .into_iter()
        .flatten()
        .filter(|(code, _)| code.as_str() != NOT_A_LANGUAGE && is_language_code(code))
        .map(|(code, files)| SubtitleLang {
            code: code.clone(),
            name: files
                .iter()
                .filter_map(|file| file.name.as_deref())
                .map(str::trim)
                .find(|name| !name.is_empty())
                .unwrap_or(code)
                .to_owned(),
            auto,
        })
        .collect()
}

/// A language the site has written subtitles for needs no automatic copy of it.
fn without_repeated_autos(list: Vec<SubtitleLang>) -> Vec<SubtitleLang> {
    let manual: Vec<String> = list
        .iter()
        .filter(|lang| !lang.auto)
        .map(|lang| lang.code.clone())
        .collect();
    list.into_iter()
        .filter(|lang| !lang.auto || !manual.contains(&lang.code))
        .collect()
}

/// Returns the title, else the id, else `video`.
fn title_of(raw: &RawInfo) -> String {
    [&raw.title, &raw.id]
        .into_iter()
        .flatten()
        .find(|text| !text.trim().is_empty())
        .map_or_else(|| FALLBACK_NAME.to_owned(), |text| text.trim().to_owned())
}

/// Converts a flat playlist entry. Entries without a usable web link give
/// `None`, since they cannot be downloaded.
fn playlist_entry(raw: &RawInfo) -> Option<PlaylistEntry> {
    let url = raw
        .url
        .clone()
        .or_else(|| raw.webpage_url.clone())
        .filter(|url| validate_url(url).is_ok())?;
    let title = match title_of(raw) {
        // A flat entry with no title and no id is better named by its link.
        title if title == FALLBACK_NAME => url.clone(),
        title => title,
    };
    Some(PlaylistEntry { url, title })
}
