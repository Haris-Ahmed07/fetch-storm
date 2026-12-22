//! Types shared by the application shell and its components.

use std::collections::HashMap;
use std::path::PathBuf;

use dioxus::prelude::*;
use fetchstorm_core::engine::ProgressEvent;
use fetchstorm_core::model::{Download, Status};

use crate::services::Services;

/// Which downloads the table shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFilter {
    All,
    Only(Status),
}

impl StatusFilter {
    /// Whether the download passes this filter.
    pub fn matches(self, download: &Download) -> bool {
        match self {
            StatusFilter::All => true,
            StatusFilter::Only(status) => download.status == status,
        }
    }
}

/// What the content column shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Downloads,
    History,
}

/// The signals that describe the download list. All of them are `Copy`.
#[derive(Clone, Copy)]
pub(super) struct ListState {
    pub downloads: Signal<Result<Vec<Download>, String>>,
    /// Latest progress of each running job, by row id.
    pub live: Signal<HashMap<i64, ProgressEvent>>,
    /// The error banner text.
    pub notice: Signal<Option<String>>,
    /// Bumped to give the queue another turn.
    pub queue_tick: Signal<u32>,
}

impl ListState {
    /// Reads the list from the store again.
    pub fn reload(mut self, services: &Services) {
        self.downloads.set(services.list());
    }

    /// Gives the queue another turn, because a slot may have freed or work arrived.
    pub fn wake_queue(mut self) {
        self.queue_tick += 1;
    }

    /// Reloads the list and wakes the queue.
    pub fn reload_and_wake(self, services: &Services) {
        self.reload(services);
        self.wake_queue();
    }

    /// Shows a message in the error banner.
    pub fn report(mut self, message: String) {
        self.notice.set(Some(message));
    }
}

/// The signals behind the add dialog.
#[derive(Clone, Copy)]
pub(super) struct AddState {
    pub visible: Signal<bool>,
    /// Links to start with. `None` opens the dialog empty.
    pub links: Signal<Option<String>>,
    pub torrents: Signal<Vec<PathBuf>>,
    /// A new number makes the dialog start again with new content.
    pub generation: Signal<u32>,
    pub default_dir: Signal<Option<PathBuf>>,
}

impl AddState {
    /// Opens a fresh dialog with the given links and torrent files.
    pub fn open_with(mut self, services: &Services, links: Option<String>, torrents: Vec<PathBuf>) {
        // The saved folder may have been removed since the last time.
        self.default_dir.set(services.default_download_dir());
        self.links.set(links);
        self.torrents.set(torrents);
        self.generation += 1;
        self.visible.set(true);
    }

    /// Opens the dialog empty. The dialog keeps its identity, so typed text stays.
    pub fn open_blank(mut self, services: &Services) {
        self.default_dir.set(services.default_download_dir());
        self.links.set(None);
        self.torrents.set(Vec::new());
        self.visible.set(true);
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::sample_download;
    use super::*;

    #[test]
    fn all_filter_matches_every_status() {
        for status in Status::ALL {
            assert!(StatusFilter::All.matches(&sample_download(status)));
        }
    }

    #[test]
    fn status_filter_matches_only_its_status() {
        let filter = StatusFilter::Only(Status::Paused);
        assert!(filter.matches(&sample_download(Status::Paused)));
        assert!(!filter.matches(&sample_download(Status::Failed)));
    }
}
