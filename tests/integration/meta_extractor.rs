use crate::common::TestContext;
use test_context::test_context;

use scraper::{Html, Selector};

#[test_context(TestContext)]
#[tokio::test]
async fn template_meta_extractor_default_settings_works(ctx: &mut TestContext) {
    let resp = reqwest::get(format!("{}/", ctx.url)).await.unwrap();

    let status = resp.status();
    let body = resp.text().await.unwrap();
    let app_settings = &ctx.settings.application;

    assert!(status.is_success());
    let document = Html::parse_document(&body);
    let html_selector = Selector::parse("html").unwrap();
    let title_selector = Selector::parse("title").unwrap();
    let html_tag = document.select(&html_selector).next().unwrap();
    let title_tag = document.select(&title_selector).next().unwrap();
    let title: String = title_tag.text().collect();

    assert_eq!(
        Some(app_settings.language.as_str()),
        html_tag.value().attr("lang")
    );

    assert_eq!(
        Some(app_settings.direction.as_str()),
        html_tag.value().attr("dir")
    );

    assert!(title.contains(&app_settings.site_name));
}
