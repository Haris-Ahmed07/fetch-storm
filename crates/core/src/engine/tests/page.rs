//! Add from page: fetching a page and listing its links.

use super::server::*;
use crate::engine::*;

#[tokio::test]
async fn page_links_are_fetched_and_resolved() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let links = engine
        .fetch_page_links(&server.url("/page"))
        .await
        .expect("links");

    assert_eq!(
        links,
        [
            server.url("/files/one.zip"),
            server.url("/two.zip"),
            "http://other.example/four.png".to_owned(),
        ]
    );
}

#[tokio::test]
async fn page_links_resolve_against_the_address_after_redirects() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let links = engine
        .fetch_page_links(&server.url("/page-redirect"))
        .await
        .expect("links");

    assert!(links.contains(&server.url("/files/sub/two.zip")));
}

#[tokio::test]
async fn a_page_bigger_than_the_cap_is_refused() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let result = engine.fetch_page_links(&server.url("/bigpage")).await;

    assert!(matches!(result, Err(EngineError::PageTooBig)));
}

#[tokio::test]
async fn a_page_redirect_to_another_scheme_is_refused() {
    let server = start_server().await;
    let engine = Engine::new().expect("engine");

    let result = engine
        .fetch_page_links(&server.url("/page-redirect-ftp"))
        .await;

    assert!(matches!(result, Err(EngineError::Network(_))));
}

#[tokio::test]
async fn a_page_address_must_be_http_or_https() {
    let engine = Engine::new().expect("engine");

    let result = engine.fetch_page_links("file:///etc/passwd").await;

    assert!(matches!(result, Err(EngineError::UnsupportedScheme(_))));
}
