//! Text forms of the subtitle and audio choices in the `video_sub_tracks` and `video_audio` columns.

use super::constants::{
    AUDIO_ALL_PREFIX, AUDIO_ALL_TEXT, AUDIO_LANG_PREFIX, SUB_AUTO_PREFIX, SUB_TRACK_SEPARATOR,
};
use crate::model::{AudioChoice, SubtitleTrack};

/// Joins the tracks into one text, for example `en,auto:fr`.
pub(super) fn encode_tracks(tracks: &[SubtitleTrack]) -> String {
    let parts: Vec<String> = tracks
        .iter()
        .map(|track| {
            let prefix = if track.auto() { SUB_AUTO_PREFIX } else { "" };
            format!("{prefix}{}", track.lang())
        })
        .collect();
    parts.join(&SUB_TRACK_SEPARATOR.to_string())
}

/// Reads the text of [`encode_tracks`]. Returns `None` when a code is not valid.
pub(super) fn decode_tracks(text: &str) -> Option<Vec<SubtitleTrack>> {
    text.split(SUB_TRACK_SEPARATOR)
        .map(|part| match part.strip_prefix(SUB_AUTO_PREFIX) {
            Some(lang) => SubtitleTrack::new(lang, true),
            None => SubtitleTrack::new(part, false),
        })
        .collect()
}

/// Returns the column text of an audio choice. `None` is the default, stored as NULL.
pub(super) fn encode_audio(audio: &AudioChoice) -> Option<String> {
    match audio {
        AudioChoice::Default => None,
        AudioChoice::Language(code) => Some(format!("{AUDIO_LANG_PREFIX}{code}")),
        AudioChoice::AllTracks(langs) if langs.is_empty() => Some(AUDIO_ALL_TEXT.to_owned()),
        AudioChoice::AllTracks(langs) => Some(format!(
            "{AUDIO_ALL_PREFIX}{}",
            langs.join(&SUB_TRACK_SEPARATOR.to_string())
        )),
    }
}

/// Reads the text of [`encode_audio`]. Returns `None` when the text is not valid.
pub(super) fn decode_audio(text: Option<&str>) -> Option<AudioChoice> {
    match text {
        None => Some(AudioChoice::Default),
        // Rows saved before the list existed hold only `all`.
        Some(AUDIO_ALL_TEXT) => Some(AudioChoice::AllTracks(Vec::new())),
        Some(other) if other.starts_with(AUDIO_ALL_PREFIX) => decode_all_tracks(other),
        Some(other) => AudioChoice::language(other.strip_prefix(AUDIO_LANG_PREFIX)?),
    }
}

/// Reads the `all:en,hi` form. Every code must be safe, so a damaged value gives `None`
/// and is reported, not trimmed.
fn decode_all_tracks(text: &str) -> Option<AudioChoice> {
    let list = text.strip_prefix(AUDIO_ALL_PREFIX)?;
    let langs: Vec<String> = list.split(SUB_TRACK_SEPARATOR).map(str::to_owned).collect();
    let choice = AudioChoice::all_tracks(&langs);
    (choice == AudioChoice::AllTracks(langs)).then_some(choice)
}
