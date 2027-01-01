use crate::common::TestContext;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn rss_feed_works(ctx: &mut TestContext) {
    let base = ctx
        .settings
        .application
        .base_url
        .trim_end_matches('/')
        .to_owned();
    let resp = reqwest::get(ctx.url("/feed.rss")).await.unwrap();
    let status = resp.status();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let has_last_modified = resp.headers().contains_key(reqwest::header::LAST_MODIFIED);
    let body = resp.text().await.unwrap();

    assert!(status.is_success());
    assert_eq!(
        content_type.as_deref(),
        Some("application/rss+xml; charset=utf-8")
    );
    assert!(has_last_modified);
    assert!(body.contains(r#"<rss version="2.0""#));
    assert!(body.contains(r#"<title>Hello, Lahak</title>"#));
    assert!(body.contains(&format!("<link>{base}/</link>")));
    assert!(body.contains(&format!(
        r#"<atom:link href="{base}/feed.rss" rel="self" type="application/rss+xml" />"#
    )));
    assert!(body.contains("https://docs.lahak.dev/"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn rss_feed_supports_conditional_requests(ctx: &mut TestContext) {
    let client = reqwest::Client::new();
    let resp = client.get(ctx.url("/feed.rss")).send().await.unwrap();
    assert!(resp.status().is_success());
    let etag = resp
        .headers()
        .get(reqwest::header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let last_modified = resp
        .headers()
        .get(reqwest::header::LAST_MODIFIED)
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(etag.starts_with('"') && etag.ends_with('"'));

    let resp = client
        .get(ctx.url("/feed.rss"))
        .header(reqwest::header::IF_NONE_MATCH, etag)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), reqwest::StatusCode::NOT_MODIFIED);
    assert!(resp.bytes().await.unwrap().is_empty());

    let resp = client
        .get(ctx.url("/feed.rss"))
        .header(reqwest::header::IF_MODIFIED_SINCE, last_modified)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), reqwest::StatusCode::NOT_MODIFIED);
    assert!(resp.bytes().await.unwrap().is_empty());
}

#[test_context(TestContext)]
#[tokio::test]
async fn atom_feed_works(ctx: &mut TestContext) {
    let base = ctx
        .settings
        .application
        .base_url
        .trim_end_matches('/')
        .to_owned();
    let resp = reqwest::get(ctx.url("/feed.atom")).await.unwrap();
    let status = resp.status();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = resp.text().await.unwrap();

    assert!(status.is_success());
    assert_eq!(
        content_type.as_deref(),
        Some("application/atom+xml; charset=utf-8")
    );
    assert!(body.contains(r#"<feed xmlns="http://www.w3.org/2005/Atom""#));
    assert!(body.contains(r#"<title>Hello, Lahak</title>"#));
    assert!(body.contains(&format!(
        r#"<link href="{base}/feed.atom" rel="self" type="application/atom+xml" />"#
    )));
}

#[test_context(TestContext)]
#[tokio::test]
async fn index_links_to_feeds(ctx: &mut TestContext) {
    let body = reqwest::get(ctx.url("/"))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();

    assert!(body.contains(
        r#"<link rel="alternate" type="application/rss+xml" title="Lahak" href="/feed.rss">"#
    ));
    assert!(body.contains(
        r#"<link rel="alternate" type="application/atom+xml" title="Lahak" href="/feed.atom">"#
    ));
    assert!(body.contains(r#"href="/feed.rss">RSS</a>"#));
    assert!(body.contains(r#"href="/feed.atom">Atom</a>"#));
}
