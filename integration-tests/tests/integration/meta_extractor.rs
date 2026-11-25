use crate::common::{
    configure_database, drop_test_database, get_tests_configuration, spawn_test_app, TestContext,
};
use test_context::test_context;

use scraper::{ElementRef, Html, Selector};

fn get_tag<'a>(document: &'a Html, tag: &'a str) -> ElementRef<'a> {
    let selector = Selector::parse(tag).unwrap();
    document.select(&selector).next().unwrap()
}

#[test_context(TestContext)]
#[tokio::test]
async fn template_meta_extractor_default_settings_works(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/")).await.unwrap();

    let status = resp.status();
    let body = resp.text().await.unwrap();
    let app_settings = &ctx.settings.application;

    assert!(status.is_success());
    let document = Html::parse_document(&body);
    let html_tag = get_tag(&document, "html");
    let title_tag = get_tag(&document, "title");
    let title: String = title_tag.text().collect();

    assert_eq!(
        Some(ctx.settings.i18n.language.as_str()),
        html_tag.value().attr("lang")
    );

    assert_eq!(
        Some(ctx.settings.i18n.direction.as_str()),
        html_tag.value().attr("dir")
    );

    assert!(title.contains(&app_settings.site_name));
}

#[test_context(TestContext)]
#[tokio::test]
async fn template_meta_providers_contribute_to_rendered_pages(ctx: &mut TestContext) {
    let response = reqwest::get(ctx.url("/")).await.unwrap();
    let body = response.text().await.unwrap();

    assert!(
        body.contains("Hello from a template metadata provider"),
        "provider metadata was not rendered: {body}"
    );
    assert!(body.contains("data-provider-meta"));
}

#[tokio::test]
async fn template_meta_extractor_custom_settings_works() {
    // we do it manually here, not via TestContext, to override settings
    let mut settings = get_tests_configuration();

    let lang = "he";
    let direction = "rtl";
    let site_name = "Dummy";

    settings.i18n.language = lang.to_string();
    settings.i18n.direction = direction.to_string();
    settings.application.site_name = site_name.to_string();

    let db_pool = configure_database(&settings).await;
    let (url, server_handle) = spawn_test_app(&settings).await;
    let resp = reqwest::get(format!("{url}/")).await.unwrap();

    let body = resp.text().await.unwrap();
    let document = Html::parse_document(&body);
    let html_tag = get_tag(&document, "html");
    let title_tag = get_tag(&document, "title");
    let title: String = title_tag.text().collect();

    assert_eq!(Some(lang), html_tag.value().attr("lang"));

    assert_eq!(Some(direction), html_tag.value().attr("dir"));

    assert!(title.contains(site_name));

    drop_test_database(&settings.database, db_pool, server_handle).await;
}
