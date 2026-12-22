//! What the user picked for a video row in the add dialog.

use fetchstorm_core::model::{
    output_container, AudioChoice, Container, SubtitleChoice, SubtitleTrack, VideoOptions,
};
use fetchstorm_core::video::{
    default_height, playlist_qualities, MediaInfo, SubtitleLang, DEFAULT_AUDIO_KBPS,
};

/// The text of the closed subtitle picker when nothing is picked.
const SUBTITLES_OFF: &str = "Off";
/// How many subtitle names the closed picker shows before it counts the rest.
const SUMMARY_NAMES: usize = 2;

/// Shown when the output becomes MKV, so the user knows why the file type changed.
pub const MKV_HINT: &str = "Saved as MKV so every track fits in one file.";

/// What the user picked for a video row.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoChoice {
    pub audio_only: bool,
    pub height: Option<u32>,
    pub audio_kbps: u32,
    /// The subtitle languages, in the order they were picked. Empty means no subtitles. MP4 only.
    pub subtitles: Vec<SubtitleLang>,
    /// Whether to put the subtitles in the video file instead of .srt files next to it.
    pub embed_subs: bool,
    /// The preferred audio language, or `None` for the default audio.
    pub audio_lang: Option<String>,
    /// Whether to keep one audio track per language. It overrides `audio_lang`.
    pub all_audio: bool,
    /// The audio languages the site listed when the link was checked.
    pub audio_langs: Vec<String>,
    /// One flag per playlist entry. Empty for a single video.
    pub picked: Vec<bool>,
}

impl VideoChoice {
    /// The default choice for the media a link turned out to be. Subtitles go into the
    /// file, so a download ends as one merged file.
    pub(super) fn for_media(media: Option<&MediaInfo>) -> Self {
        let (height, picked, audio_langs) = match media {
            Some(MediaInfo::Video {
                qualities,
                audio_langs,
                ..
            }) => (default_height(qualities), Vec::new(), audio_langs.clone()),
            Some(MediaInfo::Playlist { entries, .. }) => (
                default_height(&playlist_qualities()),
                vec![true; entries.len()],
                Vec::new(),
            ),
            None => (None, Vec::new(), Vec::new()),
        };
        Self {
            audio_only: false,
            height,
            audio_kbps: DEFAULT_AUDIO_KBPS,
            subtitles: Vec::new(),
            embed_subs: true,
            audio_lang: None,
            all_audio: false,
            audio_langs,
            picked,
        }
    }

    /// The video options the choice stands for.
    pub fn options(&self) -> VideoOptions {
        if self.audio_only {
            VideoOptions::Mp3 {
                audio_kbps: self.audio_kbps,
            }
        } else {
            VideoOptions::Mp4 {
                max_height: self.height,
                subtitles: self.subtitle_choice(),
                audio: self.audio_choice(),
            }
        }
    }

    /// The picked subtitle languages with the embed setting, if any.
    fn subtitle_choice(&self) -> Option<SubtitleChoice> {
        let tracks = self
            .subtitles
            .iter()
            .filter_map(|lang| SubtitleTrack::new(&lang.code, lang.auto))
            .collect();
        SubtitleChoice::new(tracks, self.embed_subs)
    }

    /// The audio the choice stands for. An unsafe code falls back to the default audio.
    fn audio_choice(&self) -> AudioChoice {
        if self.all_audio {
            return AudioChoice::all_tracks(&self.audio_langs);
        }
        self.audio_lang
            .as_deref()
            .and_then(AudioChoice::language)
            .unwrap_or_default()
    }

    /// Whether this subtitle language is picked.
    pub fn has_subtitle(&self, lang: &SubtitleLang) -> bool {
        self.subtitles
            .iter()
            .any(|picked| picked.key() == lang.key())
    }

    /// Picks the language, or unpicks it when it is already picked.
    pub fn toggle_subtitle(&mut self, lang: &SubtitleLang) {
        if self.has_subtitle(lang) {
            self.subtitles.retain(|picked| picked.key() != lang.key());
        } else {
            self.subtitles.push(lang.clone());
        }
    }

    /// The text of the closed subtitle picker: Off, up to two names, then how many more,
    /// for example `English, Urdu +3`.
    pub fn subtitle_summary(&self) -> String {
        if self.subtitles.is_empty() {
            return SUBTITLES_OFF.to_owned();
        }
        let shown: Vec<&str> = self
            .subtitles
            .iter()
            .take(SUMMARY_NAMES)
            .map(|lang| lang.name.as_str())
            .collect();
        match self.subtitles.len().saturating_sub(SUMMARY_NAMES) {
            0 => shown.join(", "),
            more => format!("{} +{more}", shown.join(", ")),
        }
    }

    /// The hint for a video that is saved as MKV, or `None` when the file is MP4 or MP3.
    pub fn container_hint(&self) -> Option<&'static str> {
        (output_container(&self.options()) == Container::Mkv).then_some(MKV_HINT)
    }

    /// Whether every playlist entry is picked.
    pub fn all_picked(&self) -> bool {
        self.picked.iter().all(|&on| on)
    }

    /// Picks or unpicks every playlist entry.
    pub fn set_all(&mut self, on: bool) {
        self.picked.iter_mut().for_each(|flag| *flag = on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lang(code: &str, name: &str) -> SubtitleLang {
        SubtitleLang {
            code: code.to_owned(),
            name: name.to_owned(),
            auto: false,
        }
    }

    #[test]
    fn the_subtitle_summary_uses_names_and_counts_the_rest() {
        let mut choice = VideoChoice::for_media(None);
        assert_eq!(choice.subtitle_summary(), "Off");
        choice.toggle_subtitle(&lang("en", "English"));
        assert_eq!(choice.subtitle_summary(), "English");
        choice.toggle_subtitle(&lang("pt-BR", "Portuguese (Brazil)"));
        assert_eq!(choice.subtitle_summary(), "English, Portuguese (Brazil)");
        for code in ["ur", "fr", "de"] {
            choice.toggle_subtitle(&lang(code, code));
        }
        assert_eq!(choice.subtitle_summary(), "English, Portuguese (Brazil) +3");
    }
}
