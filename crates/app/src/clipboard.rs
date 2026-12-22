//! Clipboard watch: find links that the user copied outside the app.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use fetchstorm_core::check::parse_links;
use tokio::sync::mpsc::{self, error::TrySendError};

use crate::diagnostics::warn_once;

const POLL_INTERVAL: Duration = Duration::from_secs(1);
/// Copied text bigger than this is a document, not a list of links.
const MAX_TEXT_BYTES: usize = 64 * 1024;
const OFFER_CHANNEL_CAPACITY: usize = 4;
const LINK_PREFIXES: [&str; 3] = ["http://", "https://", "magnet:"];

static CLIPBOARD_WARNED: AtomicBool = AtomicBool::new(false);

/// Whether the text starts with a link scheme the app can download.
fn is_supported(link: &str) -> bool {
    let lower = link.to_ascii_lowercase();
    LINK_PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
}

/// The http, https and magnet links in a text, one per line, without repeats.
fn clipboard_links(text: &str) -> Vec<String> {
    if text.len() > MAX_TEXT_BYTES {
        return Vec::new();
    }
    parse_links(text)
        .into_iter()
        .filter(|link| is_supported(link))
        .collect()
}

/// Remembers the last clipboard text, so each new text is judged once.
#[derive(Debug, Default)]
struct ClipboardWatch {
    started: bool,
    last: Option<String>,
}

impl ClipboardWatch {
    /// Forgets everything. The next text only sets the starting point again.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Links to offer for the current clipboard text, or `None`.
    ///
    /// The first text is only a starting point: it was there before the watch began.
    /// While the app has focus, a copy came from inside the app, so it is not offered.
    fn observe(&mut self, text: &str, app_focused: bool) -> Option<Vec<String>> {
        if self.last.as_deref() == Some(text) {
            return None;
        }
        let first = !self.started;
        self.started = true;
        self.last = Some(text.to_owned());
        if first || app_focused {
            return None;
        }
        let links = clipboard_links(text);
        (!links.is_empty()).then_some(links)
    }
}

thread_local! {
    /// Kept after a copy. On Linux the copied text is gone once the last handle drops.
    static COPY_HANDLE: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) };
}

/// Puts text on the clipboard. Call it from the UI thread, which owns the handle.
pub fn copy_text(text: &str) -> Result<(), String> {
    COPY_HANDLE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let clipboard = match slot.as_mut() {
            Some(open) => open,
            None => slot.insert(
                arboard::Clipboard::new()
                    .map_err(|error| format!("Cannot open the clipboard: {error}"))?,
            ),
        };
        clipboard
            .set_text(text)
            .map_err(|error| format!("Cannot copy to the clipboard: {error}"))
    })
}

/// Starts the polling thread. It reads the clipboard once a second while `enabled`
/// is set, off the UI thread, and sends each offer of links on the channel.
pub fn spawn_watcher(
    enabled: Arc<AtomicBool>,
    app_focused: Arc<AtomicBool>,
) -> mpsc::Receiver<Vec<String>> {
    let (tx, rx) = mpsc::channel(OFFER_CHANNEL_CAPACITY);
    let started = thread::Builder::new()
        .name("clipboard-watch".to_owned())
        .spawn(move || run(&enabled, &app_focused, &tx));
    if let Err(error) = started {
        warn_once(
            &CLIPBOARD_WARNED,
            &format!("clipboard watch is off: {error}"),
        );
    }
    rx
}

/// Polls the clipboard on its own thread and sends each new batch of links to `tx`.
fn run(enabled: &AtomicBool, app_focused: &AtomicBool, tx: &mpsc::Sender<Vec<String>>) {
    let mut watch = ClipboardWatch::default();
    let mut clipboard = None;
    loop {
        thread::sleep(POLL_INTERVAL);
        if !enabled.load(Ordering::Relaxed) {
            watch.reset();
            continue;
        }
        if clipboard.is_none() {
            match arboard::Clipboard::new() {
                Ok(opened) => clipboard = Some(opened),
                Err(error) => {
                    warn_once(
                        &CLIPBOARD_WARNED,
                        &format!("clipboard watch cannot open the clipboard: {error}"),
                    );
                    continue;
                }
            }
        }
        let Some(open) = clipboard.as_mut() else {
            continue;
        };
        // An image or an empty clipboard is an error here. It only means no text.
        let Ok(text) = open.get_text() else {
            continue;
        };
        if let Some(links) = watch.observe(&text, app_focused.load(Ordering::Relaxed)) {
            match tx.try_send(links) {
                // The window is gone, so the thread can stop.
                Err(TrySendError::Closed(_)) => return,
                // The window has not shown the last offer yet. Drop this one.
                Ok(()) | Err(TrySendError::Full(_)) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_https_and_magnet_lines_are_links() {
        let text = "hello\nhttps://a.com/x\n  HTTP://b.com/y  \nftp://c.com/z\nmagnet:?xt=urn:btih:abc\nhttps://a.com/x";
        assert_eq!(
            clipboard_links(text),
            [
                "https://a.com/x",
                "HTTP://b.com/y",
                "magnet:?xt=urn:btih:abc"
            ]
        );
    }

    #[test]
    fn plain_text_has_no_links() {
        assert!(clipboard_links("just words, no links").is_empty());
        assert!(clipboard_links("").is_empty());
    }

    #[test]
    fn a_huge_text_is_not_searched() {
        let text = format!("https://a.com/x\n{}", "a".repeat(MAX_TEXT_BYTES));
        assert!(clipboard_links(&text).is_empty());
    }

    #[test]
    fn the_first_text_is_only_a_starting_point() {
        let mut watch = ClipboardWatch::default();
        assert_eq!(watch.observe("https://a.com/x", false), None);
        assert_eq!(
            watch.observe("https://a.com/y", false),
            Some(vec!["https://a.com/y".to_owned()])
        );
    }

    #[test]
    fn the_same_text_is_offered_once() {
        let mut watch = ClipboardWatch::default();
        watch.observe("start", false);
        assert!(watch.observe("https://a.com/x", false).is_some());
        assert_eq!(watch.observe("https://a.com/x", false), None);
        assert_eq!(watch.observe("https://a.com/x", false), None);
    }

    #[test]
    fn a_copy_inside_the_app_is_not_offered_later() {
        let mut watch = ClipboardWatch::default();
        watch.observe("start", false);
        assert_eq!(watch.observe("https://a.com/x", true), None);
        // The user leaves the app. The same text must not appear now.
        assert_eq!(watch.observe("https://a.com/x", false), None);
    }

    #[test]
    fn text_without_links_is_not_offered() {
        let mut watch = ClipboardWatch::default();
        watch.observe("start", false);
        assert_eq!(watch.observe("some words", false), None);
    }

    #[test]
    fn a_reset_makes_the_next_text_a_starting_point_again() {
        let mut watch = ClipboardWatch::default();
        watch.observe("start", false);
        watch.reset();
        assert_eq!(watch.observe("https://a.com/x", false), None);
    }
}
