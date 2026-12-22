//! "Add from page": fetch a web page and list the links it holds.

use std::collections::HashSet;

use reqwest::header::CONTENT_LENGTH;
use reqwest::{Client, Url};
use scraper::{Html, Selector};

use super::client::ensure_success;
use super::constants::{LINK_ATTRIBUTES, MAX_PAGE_BYTES, PAGE_TIMEOUT};
use super::error::EngineError;

/// Fetches the page and returns its `http` and `https` links, in page order without repeats.
///
/// # Errors
///
/// Returns an error when the page is too big, too slow or cannot be fetched.
pub(super) async fn fetch_links(client: &Client, url: Url) -> Result<Vec<String>, EngineError> {
    let html = tokio::time::timeout(PAGE_TIMEOUT, fetch_html(client, url.clone()))
        .await
        .map_err(|_| EngineError::PageTimeout {
            seconds: PAGE_TIMEOUT.as_secs(),
        })??;
    // The redirects were followed, so relative links resolve against the final address.
    Ok(extract_links(&html.text, &html.url))
}

/// A fetched page body with the address it was finally served from.
struct Page {
    url: Url,
    text: String,
}

/// Downloads the page body, refusing one that is bigger than [`MAX_PAGE_BYTES`].
async fn fetch_html(client: &Client, url: Url) -> Result<Page, EngineError> {
    let mut response = client.get(url).send().await?;
    ensure_success(&response)?;
    // Check the declared size first, then count the bytes in case the header lies.
    let declared = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    if declared.is_some_and(|length| length > MAX_PAGE_BYTES as u64) {
        return Err(EngineError::PageTooBig);
    }
    let final_url = response.url().clone();
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if body.len() + chunk.len() > MAX_PAGE_BYTES {
            return Err(EngineError::PageTooBig);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Page {
        url: final_url,
        // A wrong guess at the encoding only damages text, and links are plain ASCII.
        text: String::from_utf8_lossy(&body).into_owned(),
    })
}

/// Returns the `http` and `https` links in the `href` and `src` attributes of `html`,
/// resolved against `base`.
///
/// Fragments are dropped and repeats removed.
#[must_use]
pub fn extract_links(html: &str, base: &Url) -> Vec<String> {
    let Ok(selector) = Selector::parse("[href], [src]") else {
        return Vec::new();
    };
    let document = Html::parse_document(html);
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    for element in document.select(&selector) {
        for attribute in LINK_ATTRIBUTES {
            let Some(link) = element
                .value()
                .attr(attribute)
                .and_then(|value| resolve(base, value))
            else {
                continue;
            };
            if seen.insert(link.clone()) {
                links.push(link);
            }
        }
    }
    links
}

/// Resolves `value` against `base`, keeping only `http` and `https` links.
fn resolve(base: &Url, value: &str) -> Option<String> {
    let mut url = base.join(value.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    url.set_fragment(None);
    // Square brackets would read as a batch pattern in the add dialog.
    Some(url.as_str().replace('[', "%5B").replace(']', "%5D"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../tests/fixtures/page.html");

    fn base() -> Url {
        Url::parse("https://example.com/pub/files/").expect("base url")
    }

    #[test]
    fn the_fixture_gives_resolved_http_links_without_repeats() {
        assert_eq!(
            extract_links(FIXTURE, &base()),
            [
                "https://example.com/static/site.css",
                "https://example.com/pub/files/js/app.js",
                "https://example.com/pub/",
                "https://example.com/pub/files/linux-6.1.tar.xz",
                "https://example.com/abs/path/file.iso",
                "https://other.example.org/dl/tool.zip?x=1&y=2",
                "https://cdn.example.net/lib.js",
                "http://plain.example.com/a.txt",
                "https://example.com/pub/files/",
                "https://example.com/pub/files/spaced.txt",
                "https://example.com/pub/files/a%5B1-3%5D.zip",
                "https://example.com/pub/files/images/logo.png",
                "https://media.example.com/clip.mp4",
                "https://example.com/pub/files/clip.webm",
            ]
        );
    }

    #[test]
    fn other_schemes_are_dropped() {
        let html = r#"<a href="mailto:a@b.c">m</a><a href="ftp://h/f">f</a>
            <a href="javascript:x()">j</a><a href="data:text/plain,hi">d</a>
            <a href="file:///etc/passwd">l</a><a href="magnet:?xt=urn:btih:abc">g</a>"#;
        assert!(extract_links(html, &base()).is_empty());
    }

    #[test]
    fn a_page_without_links_gives_an_empty_list() {
        assert!(extract_links("", &base()).is_empty());
        assert!(extract_links("<p>no links here</p>", &base()).is_empty());
    }

    #[test]
    fn broken_html_is_still_read() {
        let html = r#"<a href="one.zip">one<a href=two.zip>two<div><img src='three.png'"#;
        assert_eq!(
            extract_links(html, &base()),
            [
                "https://example.com/pub/files/one.zip",
                "https://example.com/pub/files/two.zip",
            ]
        );
    }

    #[test]
    fn extracted_links_cannot_start_a_batch_pattern() {
        let links = extract_links(r#"<a href="/f?id[0-9]=1">x</a>"#, &base());
        assert_eq!(links, ["https://example.com/f?id%5B0-9%5D=1"]);
        assert_eq!(
            crate::pattern::expand_links(&links[0], 1000).expect("expand"),
            links
        );
    }
}
