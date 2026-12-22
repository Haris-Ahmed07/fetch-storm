//! "Add from page": ask for a page address, list the links on it, and pick some.

use dioxus::prelude::*;
use fetchstorm_core::check::MAX_LINKS;

use crate::services::Services;

/// A page can hold thousands of links. Drawing them all would freeze the dialog,
/// so the list shows this many and the filter narrows the rest.
const RENDER_LIMIT: usize = 300;
const URL_PLACEHOLDER: &str = "https://example.com/downloads/";
const FILTER_PLACEHOLDER: &str = "Filter by extension or text, like .zip, .iso";
const NO_URL_ERROR: &str = "Paste the address of a web page.";
const NO_LINKS_ERROR: &str = "No http or https links were found on that page.";

/// True when the link fits the filter. Terms are separated by commas, and a link
/// fits when any term does. A term that starts with a dot is an extension and is
/// matched at the end of the path. Any other term is searched in the whole link.
/// Case does not matter, and an empty filter fits every link.
fn matches_filter(link: &str, filter: &str) -> bool {
    let terms: Vec<String> = filter
        .split(',')
        .map(|term| term.trim().to_lowercase())
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return true;
    }
    let link = link.to_lowercase();
    let path = link.split(['?', '#']).next().unwrap_or(&link);
    terms.iter().any(|term| {
        if term.starts_with('.') {
            path.ends_with(term.as_str())
        } else {
            link.contains(term.as_str())
        }
    })
}

/// Adds the picked links to what is already in the links box, one per line.
pub fn append_links(existing: &str, links: &[String]) -> String {
    let existing = existing.trim_end();
    if existing.is_empty() {
        return links.join("\n");
    }
    format!("{existing}\n{}", links.join("\n"))
}

/// The links of a page, which of them are picked, and the filter text.
#[derive(Debug, Clone, PartialEq)]
pub struct PageList {
    links: Vec<String>,
    picked: Vec<bool>,
    filter: String,
}

impl PageList {
    /// Nothing is picked at first, because a page mostly holds links nobody wants.
    pub fn new(links: Vec<String>) -> Self {
        Self {
            picked: vec![false; links.len()],
            links,
            filter: String::new(),
        }
    }

    /// The filter text.
    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// Sets the filter text.
    fn set_filter(&mut self, filter: String) {
        self.filter = filter;
    }

    /// How many links the page holds.
    pub fn total(&self) -> usize {
        self.links.len()
    }

    /// Indexes of the links that fit the filter.
    pub fn visible(&self) -> Vec<usize> {
        (0..self.links.len())
            .filter(|&index| matches_filter(&self.links[index], &self.filter))
            .collect()
    }

    /// The link at the index, or an empty text.
    pub fn link(&self, index: usize) -> &str {
        self.links.get(index).map_or("", String::as_str)
    }

    /// Whether the link at the index is picked.
    fn is_picked(&self, index: usize) -> bool {
        self.picked.get(index).copied().unwrap_or(false)
    }

    /// Picks or unpicks one link.
    pub fn set_picked(&mut self, index: usize, on: bool) {
        if let Some(flag) = self.picked.get_mut(index) {
            *flag = on;
        }
    }

    /// Picks or unpicks every link that fits the filter. Others keep their state.
    fn set_visible_picked(&mut self, on: bool) {
        for index in self.visible() {
            self.picked[index] = on;
        }
    }

    /// Whether every link that fits the filter is picked.
    fn all_visible_picked(&self) -> bool {
        let visible = self.visible();
        !visible.is_empty() && visible.iter().all(|&index| self.picked[index])
    }

    /// Every picked link, also the ones the filter hides now. The count on screen
    /// is the same number, so the user always sees what will be added.
    pub fn picked_links(&self) -> Vec<String> {
        self.links
            .iter()
            .zip(&self.picked)
            .filter(|(_, &on)| on)
            .map(|(link, _)| link.clone())
            .collect()
    }
}

/// The filter box and the list with its check boxes.
#[component]
pub fn PageListView(list: Signal<PageList>, disabled: bool) -> Element {
    let view = list.read();
    let visible = view.visible();
    let picked = view.picked_links().len();
    let all_picked = view.all_visible_picked();
    let filter = view.filter().to_owned();
    let shown: Vec<(usize, String, bool)> = visible
        .iter()
        .take(RENDER_LIMIT)
        .map(|&index| (index, view.link(index).to_owned(), view.is_picked(index)))
        .collect();
    let total = view.total();
    drop(view);
    let hidden = visible.len().saturating_sub(RENDER_LIMIT);

    rsx! {
        input {
            class: "input page-filter",
            r#type: "text",
            placeholder: FILTER_PLACEHOLDER,
            spellcheck: "false",
            autocomplete: "off",
            aria_label: "Filter links",
            disabled,
            value: "{filter}",
            oninput: move |event| list.write().set_filter(event.value()),
            onkeydown: move |event| {
                // Enter in the filter must not submit the dialog.
                if event.key() == Key::Enter {
                    event.prevent_default();
                }
            },
        }
        div { class: "playlist page-list",
            label { class: "playlist-all",
                input {
                    r#type: "checkbox",
                    disabled: disabled || visible.is_empty(),
                    checked: all_picked,
                    onchange: move |event| list.write().set_visible_picked(event.checked()),
                }
                "Select all"
                span { class: "check-meta page-count",
                    "{picked} of {total} selected, {visible.len()} shown"
                }
            }
            for (index , link , on) in shown {
                label { class: "playlist-entry", key: "{index}",
                    input {
                        r#type: "checkbox",
                        disabled,
                        checked: on,
                        onchange: move |event| list.write().set_picked(index, event.checked()),
                    }
                    span { class: "check-title", title: "{link}", "{link}" }
                }
            }
            if visible.is_empty() {
                p { class: "dialog-hint", "No link fits the filter." }
            }
            if hidden > 0 {
                p { class: "dialog-hint",
                    "{hidden} more links are not drawn. Use the filter to narrow the list."
                }
            }
        }
    }
}

/// Why the picked links cannot be used, if they cannot.
fn pick_problem(picked: usize) -> Option<String> {
    (picked > MAX_LINKS).then(|| format!("Pick at most {MAX_LINKS} links."))
}

/// The text of the confirm button for a number of picked links.
fn use_label(picked: usize) -> String {
    match picked {
        1 => "Use 1 link".to_owned(),
        n => format!("Use {n} links"),
    }
}

/// The whole dialog: page address, list, and the buttons. It sits above the add dialog.
#[component]
pub fn PageLinksDialog(
    services: Services,
    /// Called with the picked links when the user takes them.
    on_use: EventHandler<Vec<String>>,
    on_back: EventHandler<()>,
) -> Element {
    let mut url = use_signal(String::new);
    let mut list = use_signal(|| PageList::new(Vec::new()));
    let mut error = use_signal(|| None::<String>);
    let mut loading = use_signal(|| false);

    let fetch = use_callback(move |()| {
        let page = url.peek().trim().to_owned();
        if page.is_empty() {
            error.set(Some(NO_URL_ERROR.to_owned()));
            return;
        }
        if *loading.peek() {
            return;
        }
        loading.set(true);
        error.set(None);
        list.set(PageList::new(Vec::new()));
        let services = services.clone();
        spawn(async move {
            match services.fetch_page_links(&page).await {
                Ok(links) if links.is_empty() => error.set(Some(NO_LINKS_ERROR.to_owned())),
                Ok(links) => list.set(PageList::new(links)),
                Err(message) => error.set(Some(message)),
            }
            loading.set(false);
        });
    });

    let picked = list.read().picked_links();
    let blocker = pick_problem(picked.len());
    let can_use = !picked.is_empty() && blocker.is_none();

    rsx! {
        div {
            class: "overlay",
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    // The add dialog around this one would close on the same key.
                    event.stop_propagation();
                    on_back.call(());
                }
            },
            form {
                class: "dialog dialog-wide",
                role: "dialog",
                "aria-modal": "true",
                "aria-labelledby": "page-title",
                onsubmit: move |event| event.prevent_default(),
                h2 { id: "page-title", class: "dialog-title", "Add from page" }
                label { class: "dialog-label", r#for: "page-url", "Page address" }
                div { class: "page-url-row",
                    input {
                        id: "page-url",
                        class: "input",
                        r#type: "url",
                        placeholder: URL_PLACEHOLDER,
                        autofocus: true,
                        spellcheck: "false",
                        value: "{url}",
                        oninput: move |event| url.set(event.value()),
                        onkeydown: move |event| {
                            if event.key() == Key::Enter {
                                event.prevent_default();
                                fetch.call(());
                            }
                        },
                    }
                    button {
                        class: "btn",
                        r#type: "button",
                        disabled: loading(),
                        onclick: move |_| fetch.call(()),
                        if loading() {
                            "Loading..."
                        } else {
                            "Get links"
                        }
                    }
                }
                if let Some(message) = error() {
                    p { class: "dialog-error", role: "alert", "{message}" }
                }
                if list.read().total() > 0 {
                    PageListView { list, disabled: false }
                }
                if let Some(message) = blocker {
                    p { class: "dialog-error", role: "alert", "{message}" }
                }
                div { class: "dialog-actions",
                    button {
                        class: "btn",
                        r#type: "button",
                        onclick: move |_| on_back.call(()),
                        "Back"
                    }
                    button {
                        class: "btn btn-primary",
                        r#type: "button",
                        disabled: !can_use,
                        onclick: move |_| on_use.call(picked.clone()),
                        "{use_label(picked.len())}"
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> PageList {
        PageList::new(
            [
                "https://a.com/linux-6.1.tar.xz",
                "https://a.com/ubuntu.ISO",
                "https://a.com/readme.txt?file=x.zip",
                "https://a.com/photos/cat.jpg",
                "https://a.com/archive.zip#top",
            ]
            .map(str::to_owned)
            .to_vec(),
        )
    }

    #[test]
    fn an_empty_filter_fits_everything() {
        assert!(matches_filter("https://a.com/x", ""));
        assert!(matches_filter("https://a.com/x", " , ,"));
    }

    #[test]
    fn a_dotted_term_is_an_extension_at_the_end_of_the_path() {
        assert!(matches_filter("https://a.com/ubuntu.ISO", ".iso"));
        assert!(matches_filter("https://a.com/a.zip#top", ".zip"));
        assert!(matches_filter("https://a.com/a.zip?dl=1", ".zip"));
        // The extension in the query is not the file type.
        assert!(!matches_filter(
            "https://a.com/readme.txt?file=x.zip",
            ".zip"
        ));
        assert!(!matches_filter("https://a.com/a.zip.sig", ".zip"));
    }

    #[test]
    fn other_terms_are_searched_in_the_whole_link() {
        assert!(matches_filter("https://a.com/Photos/cat.jpg", "photos"));
        assert!(matches_filter(
            "https://a.com/readme.txt?file=x.zip",
            "x.zip"
        ));
        assert!(!matches_filter("https://a.com/a", "photos"));
    }

    #[test]
    fn several_terms_fit_when_any_one_fits() {
        assert!(matches_filter("https://a.com/a.iso", ".zip, .iso"));
        assert!(matches_filter("https://a.com/a.zip", ".zip,.iso"));
        assert!(!matches_filter("https://a.com/a.jpg", ".zip,.iso"));
    }

    #[test]
    fn nothing_is_picked_at_first() {
        let list = list();
        assert_eq!(list.total(), 5);
        assert!(list.picked_links().is_empty());
        assert!(!list.all_visible_picked());
    }

    #[test]
    fn select_all_picks_only_the_links_that_fit_the_filter() {
        let mut list = list();
        list.set_filter(".zip".to_owned());

        assert_eq!(list.visible(), [4]);
        list.set_visible_picked(true);

        assert!(list.all_visible_picked());
        assert_eq!(list.picked_links(), ["https://a.com/archive.zip#top"]);
        list.set_visible_picked(false);
        assert!(list.picked_links().is_empty());
    }

    #[test]
    fn a_pick_survives_a_change_of_the_filter() {
        let mut list = list();
        list.set_picked(3, true);

        list.set_filter(".iso".to_owned());

        assert_eq!(list.visible(), [1]);
        assert!(!list.all_visible_picked());
        assert_eq!(list.picked_links(), ["https://a.com/photos/cat.jpg"]);
    }

    #[test]
    fn a_filter_that_hides_everything_selects_nothing() {
        let mut list = list();
        list.set_filter("nothing like this".to_owned());

        assert!(list.visible().is_empty());
        assert!(!list.all_visible_picked());
        list.set_visible_picked(true);
        assert!(list.picked_links().is_empty());
    }

    #[test]
    fn a_pick_outside_the_list_is_ignored() {
        let mut list = list();
        list.set_picked(99, true);
        assert!(list.picked_links().is_empty());
        assert!(!list.is_picked(99));
    }

    #[test]
    fn picked_links_join_the_box_one_per_line() {
        let links = ["https://a.com/1".to_owned(), "https://a.com/2".to_owned()];
        assert_eq!(append_links("", &links), "https://a.com/1\nhttps://a.com/2");
        assert_eq!(
            append_links("https://x.com/f\n\n", &links),
            "https://x.com/f\nhttps://a.com/1\nhttps://a.com/2"
        );
    }

    #[test]
    fn more_than_the_link_limit_is_a_problem() {
        assert_eq!(pick_problem(0), None);
        assert_eq!(pick_problem(MAX_LINKS), None);
        assert!(pick_problem(MAX_LINKS + 1).is_some());
    }
}
