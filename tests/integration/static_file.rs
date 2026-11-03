use crate::common::TestContext;
use axum::http::header::CONTENT_TYPE;
#[cfg(feature = "admin")]
use axum::http::header::{ACCEPT_ENCODING, CONTENT_ENCODING};
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn static_file_handler_works(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/css/pico.min.css")).await.unwrap();

    let status = resp.status();

    assert!(status.is_success());
    assert_eq!(
        resp.headers().get(CONTENT_TYPE.as_str()).unwrap(),
        "text/css"
    );
}

#[cfg(feature = "admin")]
#[test_context(TestContext)]
#[tokio::test]
async fn app_static_assets_are_served_from_their_namespace(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/static/auth-admin/css/admin.min.css"))
        .await
        .unwrap();

    assert!(resp.status().is_success());
    assert_eq!(
        resp.headers().get(CONTENT_TYPE.as_str()).unwrap(),
        "text/css"
    );
    assert!(resp.text().await.unwrap().contains("admin-listing"));

    let resp = reqwest::Client::new()
        .get(ctx.url("/static/auth-admin/css/admin.min.css"))
        .header(ACCEPT_ENCODING, "gzip")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.headers().get(CONTENT_ENCODING).unwrap(), "gzip");
}

#[cfg(not(feature = "admin"))]
#[test_context(TestContext)]
#[tokio::test]
async fn unregistered_app_assets_are_not_served(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/static/auth-admin/css/admin.min.css"))
        .await
        .unwrap();

    assert_eq!(resp.status(), reqwest::StatusCode::NOT_FOUND);
}
