//! Names, limits and fixed lists of the video engine.

use std::time::Duration;

/// Name of the yt-dlp program, also used in error messages.
pub(super) const YT_DLP: &str = "yt-dlp";
/// Name of the ffmpeg program.
pub(super) const FFMPEG: &str = "ffmpeg";

/// Starts every machine-readable progress line, so it is never mixed up with the
/// file path line.
pub(super) const PROGRESS_PREFIX: &str = "SGPROG";
/// The id keeps two videos with the same title apart. `B` cuts by bytes, which
/// keeps the name under the file system limit even for long non-Latin titles.
pub(super) const OUTPUT_TEMPLATE: &str = "%(title).100B [%(id)s].%(ext)s";
/// Leaves out the dynamic-range-compressed copies of an audio stream, which sound the same
/// language twice.
pub(super) const NO_DRC_FILTER: &str = "[format_id!*=drc]";
/// The fewest languages that make "all audio tracks" differ from the single best audio.
pub(super) const MIN_MULTI_AUDIO: usize = 2;
/// The yt-dlp format of the best single audio stream.
pub(super) const BEST_AUDIO_FORMAT: &str = "ba";
/// Fields in the order `parse_progress` reads them. Missing ones print as `NA`.
pub(super) const PROGRESS_FIELDS: [&str; 5] = [
    "downloaded_bytes",
    "total_bytes",
    "total_bytes_estimate",
    "speed",
    "eta",
];

/// Enough to find the error line, without holding a whole log.
pub(super) const STDERR_TAIL_LINES: usize = 20;
/// How often a running job checks whether its priority changed enough to restart.
pub(super) const PRIORITY_CHECK: Duration = Duration::from_millis(500);

/// The name used when a video has no usable title.
pub(super) const FALLBACK_NAME: &str = "video";
/// Characters Windows and Linux do not allow in a file name.
pub(super) const FORBIDDEN_NAME_CHARS: [char; 9] = ['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// How long `yt-dlp -J` may run before it is stopped.
pub(super) const INFO_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest error text taken from the output of yt-dlp.
pub(super) const MAX_ERROR_CHARS: usize = 300;
/// The value yt-dlp prints for a stream without a video or audio codec.
pub(super) const NO_CODEC: &str = "none";
/// Keys of the subtitle maps that are not languages. A live stream lists its chat there.
pub(super) const NOT_A_LANGUAGE: &str = "live_chat";
/// Words of yt-dlp messages that say a browser's login could not be read.
pub(super) const COOKIE_FAILURES: [&str; 8] = [
    "could not find",
    "failed to",
    "unable to",
    "cannot",
    "can't",
    "permission denied",
    "locked",
    "keyring",
];

/// MP3 bitrates the user can pick, in kbps.
pub const AUDIO_BITRATES: [u32; 3] = [320, 192, 128];
/// The MP3 bitrate chosen by default, in kbps.
pub const DEFAULT_AUDIO_KBPS: u32 = 192;
/// The best quality the default choice goes up to.
pub(super) const DEFAULT_MAX_HEIGHT: u32 = 1080;
/// A flat playlist has no format list, so these common heights are offered instead.
pub(super) const PLAYLIST_HEIGHTS: [u32; 6] = [2160, 1440, 1080, 720, 480, 360];

/// The scheme of a magnet link.
pub(super) const MAGNET_SCHEME: &str = "magnet";
/// The file name ending of a torrent link.
pub(super) const TORRENT_SUFFIX: &str = ".torrent";
/// Sites yt-dlp is known to handle. A quick guess, confirmed later with `yt-dlp -J`.
pub(super) const VIDEO_HOSTS: [&str; 14] = [
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "vimeo.com",
    "facebook.com",
    "fb.watch",
    "instagram.com",
    "x.com",
    "twitter.com",
    "tiktok.com",
    "dailymotion.com",
    "twitch.tv",
    "bilibili.com",
    "soundcloud.com",
];

/// Name of the ffprobe program, which sits next to ffmpeg.
pub(super) const FFPROBE: &str = "ffprobe";
/// How long ffprobe may run on a finished file before the track check is skipped.
pub(super) const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
/// Arguments that make ffprobe print the type and language of every stream as JSON.
pub(super) const PROBE_ARGS: [&str; 6] = [
    "-v",
    "error",
    "-show_entries",
    "stream=codec_type:stream_tags=language",
    "-of",
    "json",
];
/// The `codec_type` values of ffprobe for the streams the check counts.
pub(super) const PROBE_AUDIO: &str = "audio";
pub(super) const PROBE_SUBTITLE: &str = "subtitle";
/// Language codes that name one language. yt-dlp uses two-letter codes, while ffmpeg
/// writes three-letter ones, and some languages have two of those.
pub(super) const LANGUAGE_ALIASES: [&[&str]; 30] = [
    &["en", "eng"],
    &["fr", "fra", "fre"],
    &["de", "deu", "ger"],
    &["es", "spa"],
    &["pt", "por"],
    &["it", "ita"],
    &["ru", "rus"],
    &["ja", "jpn"],
    &["ko", "kor"],
    &["zh", "zho", "chi"],
    &["ar", "ara"],
    &["hi", "hin"],
    &["ur", "urd"],
    &["bn", "ben"],
    &["tr", "tur"],
    &["nl", "nld", "dut"],
    &["pl", "pol"],
    &["sv", "swe"],
    &["id", "ind"],
    &["vi", "vie"],
    &["th", "tha"],
    &["fa", "fas", "per"],
    &["he", "heb"],
    &["el", "ell", "gre"],
    &["uk", "ukr"],
    &["cs", "ces", "cze"],
    &["ro", "ron", "rum"],
    &["ta", "tam"],
    &["te", "tel"],
    &["fil", "tl", "tgl"],
];

/// Names of common languages, by their two-letter code.
pub(super) const LANGUAGE_NAMES: [(&str, &str); 19] = [
    ("en", "English"),
    ("hi", "Hindi"),
    ("ur", "Urdu"),
    ("ar", "Arabic"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("pt", "Portuguese"),
    ("ru", "Russian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
    ("it", "Italian"),
    ("tr", "Turkish"),
    ("bn", "Bengali"),
    ("pa", "Punjabi"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("id", "Indonesian"),
];

/// How long ffmpeg may take to copy a finished file with new audio tags.
pub(super) const RETAG_TIMEOUT: Duration = Duration::from_secs(120);
/// Put before the extension of the temporary file the retag writes next to the download.
pub(super) const RETAG_MARK: &str = "retag";
