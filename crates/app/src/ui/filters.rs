//! Filtering and titling of the download list.

use fetchstorm_core::category::Category;
use fetchstorm_core::model::Download;

use super::sidebar;
use super::types::StatusFilter;

/// True when the file name holds the typed text, ignoring case.
/// An empty or blank query matches everything.
pub(super) fn name_matches(download: &Download, query: &str) -> bool {
    let query = query.trim();
    query.is_empty()
        || download
            .file_name
            .to_lowercase()
            .contains(&query.to_lowercase())
}

/// The heading above the list, from the filters the user picked.
pub(super) fn view_title(filter: StatusFilter, category: Option<Category>) -> String {
    match (filter, category) {
        (StatusFilter::All, None) => "All downloads".to_owned(),
        (StatusFilter::All, Some(category)) => category.label().to_owned(),
        (StatusFilter::Only(status), None) => sidebar::status_label(status).to_owned(),
        (StatusFilter::Only(status), Some(category)) => {
            format!("{} / {}", category.label(), sidebar::status_label(status))
        }
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::Status;

    use super::super::test_support::sample_download;
    use super::*;

    #[test]
    fn the_name_filter_ignores_case_and_blank_queries() {
        let mut download = sample_download(Status::Queued);
        download.file_name = "Ubuntu-24.04.iso".to_owned();
        assert!(name_matches(&download, ""));
        assert!(name_matches(&download, "   "));
        assert!(name_matches(&download, "ubuntu"));
        assert!(name_matches(&download, "  24.04 "));
        assert!(!name_matches(&download, "fedora"));
    }

    #[test]
    fn the_view_title_names_the_active_filters() {
        assert_eq!(view_title(StatusFilter::All, None), "All downloads");
        assert_eq!(
            view_title(StatusFilter::All, Some(Category::Music)),
            "Music"
        );
        assert_eq!(
            view_title(StatusFilter::Only(Status::Paused), None),
            "Paused"
        );
        assert_eq!(
            view_title(StatusFilter::Only(Status::Failed), Some(Category::Video)),
            "Video / Failed"
        );
    }
}
