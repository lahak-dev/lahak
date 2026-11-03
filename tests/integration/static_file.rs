use crate::common::TestContext;
use axum::http::header::CONTENT_TYPE;
#[cfg(feature = "admin")]
use axum::http::header::{ACCEPT_ENCODING, CONTENT_ENCODING};
use test_context::test_context;

#[cfg(feature = "admin")]
#[test]
fn collect_static_keeps_registered_app_assets_under_the_app_id() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let destination =
        std::env::temp_dir().join(format!("lahak-static-{}-{nonce}", std::process::id()));
    let settings = lahak::core::configuration::Settings::default();
    let registrations = lahak::server::register_apps(&settings);

    lahak::core::cli::collect_static::collect_static(&registrations, &destination, false).unwrap();

    assert!(destination
        .join("static/auth-admin/css/admin.min.css")
        .is_file());
    assert!(destination
        .join("static/auth-admin/css/admin.min.css.gz")
        .is_file());
    std::fs::remove_dir_all(destination).unwrap();
}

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
