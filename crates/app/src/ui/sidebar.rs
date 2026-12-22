//! The sidebar: status and category filters, History switch and footer actions.

use dioxus::prelude::*;
use fetchstorm_core::category::Category;
use fetchstorm_core::model::{Download, Status};

use super::components::icon::{
    Icon, ALERT, APP, ARCHIVE, BOLT, CHECK, CLOCK, DOCUMENT, DOWNLOAD, FILE, HISTORY, INFO, LIST,
    MUSIC, PAUSE, PLUG, SLIDERS, TORRENT, VIDEO,
};
use super::{StatusFilter, View};

/// The label of a status.
pub fn status_label(status: Status) -> &'static str {
    match status {
        Status::Queued => "Queued",
        Status::Downloading => "Downloading",
        Status::Paused => "Paused",
        Status::Completed => "Completed",
        Status::Failed => "Failed",
    }
}

/// How many downloads pass the filter.
fn count_matching(downloads: &[Download], filter: StatusFilter) -> usize {
    downloads.iter().filter(|d| filter.matches(d)).count()
}

/// How many downloads are in the category.
fn count_in_category(downloads: &[Download], category: Category) -> usize {
    downloads.iter().filter(|d| category.matches(d)).count()
}

/// The status filters of the sidebar with their icons.
fn filter_entries() -> Vec<(StatusFilter, &'static str, &'static str)> {
    let mut entries = vec![(StatusFilter::All, "All downloads", LIST)];
    // Downloading first, to match the order in the mockup.
    let order = [
        Status::Downloading,
        Status::Queued,
        Status::Paused,
        Status::Completed,
        Status::Failed,
    ];
    entries.extend(
        order
            .into_iter()
            .map(|s| (StatusFilter::Only(s), status_label(s), status_icon(s))),
    );
    entries
}

/// The icon path of a status.
fn status_icon(status: Status) -> &'static str {
    match status {
        Status::Queued => CLOCK,
        Status::Downloading => DOWNLOAD,
        Status::Paused => PAUSE,
        Status::Completed => CHECK,
        Status::Failed => ALERT,
    }
}

/// The icon path of a category.
fn category_icon(category: Category) -> &'static str {
    match category {
        Category::Video => VIDEO,
        Category::Software => APP,
        Category::Documents => DOCUMENT,
        Category::Music => MUSIC,
        Category::Archives => ARCHIVE,
        Category::Torrents => TORRENT,
        Category::Other => FILE,
    }
}

/// Renders the filters, the History switch and the footer actions.
#[component]
pub fn Sidebar(
    downloads: Vec<Download>,
    filter: Signal<StatusFilter>,
    category: Signal<Option<Category>>,
    selected: Signal<Option<i64>>,
    view: Signal<View>,
    on_settings: EventHandler<()>,
    on_scheduler: EventHandler<()>,
    on_extension: EventHandler<()>,
    on_about: EventHandler<()>,
) -> Element {
    rsx! {
        nav { class: "sidebar", aria_label: "Filters and tools",
            div { class: "brand",
                // Lightning bolt: the storm in the name. Decorative, the name sits beside it.
                span { class: "brand-mark",
                    Icon { path: BOLT, size: 18 }
                }
                span { class: "brand-name", "FetchStorm" }
            }
            div { class: "nav-scroll",
                h2 { class: "nav-heading", "Library" }
                for (entry, label, icon) in filter_entries() {
                    NavItem {
                        label,
                        icon,
                        count: count_matching(&downloads, entry),
                        active: view() == View::Downloads && filter() == entry,
                        onclick: move |_| {
                            filter.set(entry);
                            view.set(View::Downloads);
                            // The selected row may be hidden by the new filter.
                            selected.set(None);
                        },
                    }
                }
                h2 { class: "nav-heading", "Categories" }
                for entry in Category::ALL {
                    NavItem {
                        label: entry.label(),
                        icon: category_icon(entry),
                        count: count_in_category(&downloads, entry),
                        active: view() == View::Downloads && category() == Some(entry),
                        onclick: move |_| {
                            // A second click on the chosen category shows every category again.
                            category.set(if category() == Some(entry) { None } else { Some(entry) });
                            view.set(View::Downloads);
                            selected.set(None);
                        },
                    }
                }
            }
            div { class: "nav-foot",
                FootItem {
                    icon: HISTORY,
                    label: "History",
                    active: view() == View::History,
                    onclick: move |()| {
                        view.set(View::History);
                        selected.set(None);
                    },
                }
                FootItem { icon: SLIDERS, label: "Settings", onclick: on_settings }
                FootItem { icon: CLOCK, label: "Scheduler", onclick: on_scheduler }
                FootItem { icon: PLUG, label: "Extension", onclick: on_extension }
                FootItem { icon: INFO, label: "About", onclick: on_about }
            }
        }
    }
}

/// Renders one filter button with its count.
#[component]
fn NavItem(
    label: &'static str,
    icon: &'static str,
    count: usize,
    active: bool,
    onclick: EventHandler<MouseEvent>,
) -> Element {
    let class = if active {
        "nav-item active"
    } else {
        "nav-item"
    };
    rsx! {
        button {
            class,
            r#type: "button",
            aria_current: if active { "true" },
            // The rail hides the label, so the tooltip keeps the name.
            title: "{label}, {count}",
            onclick: move |event| onclick.call(event),
            Icon { path: icon, size: 16 }
            span { class: "nav-label", "{label}" }
            span { class: "nav-count", "{count}" }
        }
    }
}

/// Renders one footer button.
#[component]
fn FootItem(
    icon: &'static str,
    label: &'static str,
    onclick: EventHandler<()>,
    #[props(default)] active: bool,
) -> Element {
    rsx! {
        button {
            class: if active { "nav-item nav-quiet active" } else { "nav-item nav-quiet" },
            r#type: "button",
            aria_current: if active { "true" },
            title: label,
            onclick: move |_| onclick.call(()),
            Icon { path: icon, size: 16 }
            span { class: "nav-label", "{label}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use fetchstorm_core::model::Engine;

    use super::*;
    use crate::ui::test_support::sample_download;

    #[test]
    fn counts_downloads_per_category() {
        let named = |name: &str, engine: Engine| Download {
            file_name: name.to_owned(),
            engine,
            ..sample_download(Status::Queued)
        };
        let downloads = [
            named("a.exe", Engine::Http),
            named("b.iso", Engine::Http),
            named("c.mp3", Engine::Http),
            named("pack", Engine::Torrent),
            named("d.zip", Engine::Http),
        ];
        assert_eq!(count_in_category(&downloads, Category::Software), 2);
        assert_eq!(count_in_category(&downloads, Category::Music), 1);
        assert_eq!(count_in_category(&downloads, Category::Torrents), 1);
        assert_eq!(count_in_category(&downloads, Category::Archives), 1);
        assert_eq!(count_in_category(&downloads, Category::Other), 0);
        assert_eq!(count_in_category(&downloads, Category::Video), 0);
    }

    #[test]
    fn counts_downloads_per_filter() {
        let downloads = [
            sample_download(Status::Queued),
            sample_download(Status::Queued),
            sample_download(Status::Failed),
        ];
        assert_eq!(count_matching(&downloads, StatusFilter::All), 3);
        assert_eq!(
            count_matching(&downloads, StatusFilter::Only(Status::Queued)),
            2
        );
        assert_eq!(
            count_matching(&downloads, StatusFilter::Only(Status::Paused)),
            0
        );
    }
}
