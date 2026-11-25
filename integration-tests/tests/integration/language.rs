use crate::common::{
    configure_database, drop_test_database, get_client, get_tests_configuration, spawn_test_app,
    TestContext,
};
use reqwest::{
    header::{COOKIE, LOCATION, REFERER, SET_COOKIE},
    redirect::Policy,
    StatusCode,
};
use scraper::{Html, Selector};
use test_context::test_context;

fn language_cookie(response: &reqwest::Response) -> Option<String> {
    response
        .headers()
        .get_all(SET_COOKIE)
        .into_iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with("lahak_language="))
        .map(str::to_owned)
}

fn document_language(body: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("html").unwrap();
    document
        .select(&selector)
        .next()
        .and_then(|html| html.value().attr("lang"))
        .map(str::to_owned)
}

#[test_context(TestContext)]
#[tokio::test]
async fn selecting_a_language_sets_the_cookie_and_redirects(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));

    let response = client
        .get(ctx.url("/i18n/language?language=he"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/");

    let cookie = language_cookie(&response).expect("language cookie was not set");
    assert!(cookie.starts_with("lahak_language=he"));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
    assert!(cookie.contains("Max-Age=31536000"));

    let response = client.get(ctx.url("/")).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();

    assert_eq!(document_language(&body).as_deref(), Some("he"));
    assert!(body.contains("dir=\"rtl\""));
    assert!(body.contains("hreflang=\"en-US\""));
    assert!(body.contains("next=%2F"));
    assert!(body.contains("English"));
    assert!(!body.contains("אנגלית"));
    assert!(!body.contains("language=he&next="));
    assert!(!body.contains("language=he&amp;next="));
}

#[test_context(TestContext)]
#[tokio::test]
async fn language_links_use_each_languages_own_name(ctx: &mut TestContext) {
    let response = reqwest::get(ctx.url("/")).await.unwrap();
    let body = response.text().await.unwrap();

    assert_eq!(document_language(&body).as_deref(), Some("en-US"));
    assert!(body.contains("hreflang=\"he\""));
    assert!(body.contains("עברית"));
    assert!(!body.contains("hreflang=\"en-US\""));
}

#[test_context(TestContext)]
#[tokio::test]
async fn language_links_return_to_the_current_page(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let response = client.get(ctx.url("/auth/login")).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();

    let document = Html::parse_document(&body);
    let selector = Selector::parse(r#"a[href^="/i18n/language"]"#).unwrap();
    let href = document
        .select(&selector)
        .next()
        .and_then(|link| link.value().attr("href"))
        .expect("language link was not rendered");

    assert!(
        href.contains("next=%2Fauth%2Flogin"),
        "unexpected language link: {href}"
    );

    let response = client.get(ctx.url(href)).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/auth/login");
}

#[test_context(TestContext)]
#[tokio::test]
async fn language_links_preserve_the_query_string(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let response = client.get(ctx.url("/?page=2")).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();

    let document = Html::parse_document(&body);
    let selector = Selector::parse(r#"a[href^="/i18n/language"]"#).unwrap();
    let href = document
        .select(&selector)
        .next()
        .and_then(|link| link.value().attr("href"))
        .expect("language link was not rendered");

    assert!(
        href.contains("next=%2F%3Fpage%3D2"),
        "unexpected language link: {href}"
    );

    let response = client.get(ctx.url(href)).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/?page=2");
}

#[test_context(TestContext)]
#[tokio::test]
async fn unsupported_languages_are_rejected(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));

    let response = client
        .get(ctx.url("/i18n/language?language=de"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(language_cookie(&response).is_none());
}

#[test_context(TestContext)]
#[tokio::test]
async fn language_only_matches_use_the_configured_code(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let response = client
        .get(ctx.url("/i18n/language?language=he-IL"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cookie = language_cookie(&response).expect("language cookie was not set");
    assert!(cookie.starts_with("lahak_language=he"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn next_redirects_to_a_local_path(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let response = client
        .get(ctx.url("/i18n/language?language=he&next=%2Fhealth-check%3Fpage%3D2"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/health-check?page=2");
}

#[test_context(TestContext)]
#[tokio::test]
async fn next_rejects_absolute_and_protocol_relative_urls(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    for next in [
        "https%3A%2F%2Fevil.example%2F",
        "%2F%2Fevil.example%2F",
        "javascript%3Aalert%281%29",
        "%2F%5Cevil.example%2F",
    ] {
        let response = client
            .get(ctx.url(&format!("/i18n/language?language=he&next={next}")))
            .send()
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        assert_eq!(response.headers()[LOCATION], "/");
    }
}

#[test_context(TestContext)]
#[tokio::test]
async fn the_referer_is_used_when_next_is_missing(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let response = client
        .get(ctx.url("/i18n/language?language=he"))
        .header(REFERER, ctx.url("/health-check"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/health-check");
}

#[test_context(TestContext)]
#[tokio::test]
async fn current_language_extractor_uses_the_selected_language(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let response = client
        .get(ctx.url("/current-language"))
        .header(COOKIE, "lahak_language=he")
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "he/rtl");
}

#[tokio::test]
async fn disabled_i18n_uses_the_site_language() {
    let mut settings = get_tests_configuration();
    settings.i18n.enabled = false;
    settings.i18n.language = "he".to_owned();
    settings.i18n.direction = "ltr".to_owned();

    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;

    let response = reqwest::get(format!("{url}/")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();

    assert_eq!(document_language(&body).as_deref(), Some("he"));
    assert!(body.contains("dir=\"rtl\""));
    assert!(!body.contains("hreflang="));
    assert!(!body.contains("/i18n/language"));

    let response = reqwest::get(format!("{url}/i18n/language?language=en-US"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let response = reqwest::Client::new()
        .get(format!("{url}/current-language"))
        .header(COOKIE, "lahak_language=en-US")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.text().await.unwrap(), "he/rtl");

    drop_test_database(&settings.database, db_pool, server_handle).await;
}
