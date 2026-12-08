use crate::common::{
    configure_database, drop_test_database, get_tests_configuration, spawn_test_app, TestContext,
};
use lahak_demo::core::configuration::settings::LanguagePrefixMode;
use reqwest::{
    header::{COOKIE, LOCATION, SET_COOKIE},
    redirect::Policy,
    Client, StatusCode,
};
use scraper::{Html, Selector};
use test_context::test_context;

fn document_language(body: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse("html").unwrap();
    document
        .select(&selector)
        .next()
        .and_then(|html| html.value().attr("lang"))
        .map(str::to_owned)
}

fn language_link(body: &str, hreflang: &str) -> Option<String> {
    let document = Html::parse_document(body);
    let selector = Selector::parse(&format!(r#"a[hreflang="{hreflang}"]"#)).unwrap();
    document
        .select(&selector)
        .next()
        .and_then(|link| link.value().attr("href"))
        .map(str::to_owned)
}

async fn get(client: &Client, url: &str) -> reqwest::Response {
    client.get(url).send().await.unwrap()
}

#[test_context(TestContext)]
#[tokio::test]
async fn optional_mode_serves_the_default_language_without_a_prefix(_ctx: &mut TestContext) {
    let mut settings = get_tests_configuration();
    settings.i18n.language_prefix = LanguagePrefixMode::Optional;
    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let response = get(&client, &format!("{url}/")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert_eq!(document_language(&body).as_deref(), Some("en-US"));
    assert_eq!(language_link(&body, "he").as_deref(), Some("/he"));

    let response = get(&client, &format!("{url}/en/")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[LOCATION], "/");

    drop_test_database(&settings.database, db_pool, server_handle).await;
}

#[test_context(TestContext)]
#[tokio::test]
async fn optional_mode_serves_other_languages_under_their_prefix(_ctx: &mut TestContext) {
    let mut settings = get_tests_configuration();
    settings.i18n.language_prefix = LanguagePrefixMode::Optional;
    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let response = get(&client, &format!("{url}/he")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert_eq!(document_language(&body).as_deref(), Some("he"));
    assert!(body.contains("dir=\"rtl\""));
    assert_eq!(language_link(&body, "en-US").as_deref(), Some("/"));
    assert!(body.contains(r#"href="/he/auth/login?next=%2Fhe""#));

    let response = get(&client, &format!("{url}/he/health-check")).await;
    assert_eq!(response.status(), StatusCode::OK);

    drop_test_database(&settings.database, db_pool, server_handle).await;
}

#[test_context(TestContext)]
#[tokio::test]
async fn optional_mode_ignores_cookie_and_accept_language_for_urls(_ctx: &mut TestContext) {
    let mut settings = get_tests_configuration();
    settings.i18n.language_prefix = LanguagePrefixMode::Optional;
    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let response = client
        .get(format!("{url}/"))
        .header(COOKIE, "lahak_language=he")
        .header("accept-language", "he")
        .send()
        .await
        .unwrap();
    let body = response.text().await.unwrap();
    assert_eq!(document_language(&body).as_deref(), Some("en-US"));

    let response = client
        .get(format!("{url}/he"))
        .header(COOKIE, "lahak_language=en-US")
        .header("accept-language", "en-US")
        .send()
        .await
        .unwrap();
    let body = response.text().await.unwrap();
    assert_eq!(document_language(&body).as_deref(), Some("he"));

    drop_test_database(&settings.database, db_pool, server_handle).await;
}

#[test_context(TestContext)]
#[tokio::test]
async fn required_mode_redirects_unprefixed_content_to_the_default_language(
    _ctx: &mut TestContext,
) {
    let mut settings = get_tests_configuration();
    settings.i18n.language_prefix = LanguagePrefixMode::Required;
    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let response = get(&client, &format!("{url}/")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[LOCATION], "/en");

    let response = get(&client, &format!("{url}/health-check?page=2")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[LOCATION], "/en/health-check?page=2");

    let response = get(&client, &format!("{url}/auth/login")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[LOCATION], "/en/auth/login");

    let response = get(&client, &format!("{url}/css/main.min.css")).await;
    assert_eq!(response.status(), StatusCode::OK);

    drop_test_database(&settings.database, db_pool, server_handle).await;
}

#[test_context(TestContext)]
#[tokio::test]
async fn required_mode_serves_prefixed_urls_and_canonicalizes_aliases(_ctx: &mut TestContext) {
    let mut settings = get_tests_configuration();
    settings.i18n.language_prefix = LanguagePrefixMode::Required;
    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let response = get(&client, &format!("{url}/en")).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert_eq!(document_language(&body).as_deref(), Some("en-US"));
    assert_eq!(language_link(&body, "he").as_deref(), Some("/he"));

    let response = get(&client, &format!("{url}/he/health-check")).await;
    assert_eq!(response.status(), StatusCode::OK);

    let response = get(&client, &format!("{url}/he/health-check/")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[LOCATION], "/he/health-check");

    let response = get(&client, &format!("{url}/en-US/health-check")).await;
    assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(response.headers()[LOCATION], "/en/health-check");

    let response = get(&client, &format!("{url}/en/auth/login")).await;
    assert_eq!(response.status(), StatusCode::OK);

    drop_test_database(&settings.database, db_pool, server_handle).await;
}

#[test_context(TestContext)]
#[tokio::test]
async fn language_switch_endpoint_redirects_to_the_localized_url(_ctx: &mut TestContext) {
    let mut settings = get_tests_configuration();
    settings.i18n.language_prefix = LanguagePrefixMode::Required;
    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let client = Client::builder().redirect(Policy::none()).build().unwrap();

    let response = get(
        &client,
        &format!("{url}/i18n/language?language=he&next=%2Fen%2Fhealth-check"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[LOCATION], "/he/health-check");
    assert!(response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| value.starts_with("lahak_language=he")));

    drop_test_database(&settings.database, db_pool, server_handle).await;
}
