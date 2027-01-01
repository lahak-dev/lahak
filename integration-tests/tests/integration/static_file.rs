use crate::common::TestContext;
use lahak::axum::http::header::{
    ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_TYPE, ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH,
    LAST_MODIFIED, VARY,
};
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
    let registrations = lahak_demo::register_apps(&crate::common::get_tests_configuration());

    lahak_demo::core::cli::collect_static::collect_static(&registrations, &destination, false)
        .unwrap();

    assert!(destination.join("static/admin/css/admin.min.css").is_file());
    assert!(destination
        .join("static/admin/css/admin.min.css.gz")
        .is_file());
    assert!(destination.join("static/admin/css/pico.min.css").is_file());
    assert!(destination.join("static/admin/css/base.min.css").is_file());
    assert!(destination
        .join("static/admin/css/filtered-select.min.css")
        .is_file());
    assert!(destination.join("css/filtered-select.min.css").is_file());
    assert!(destination.join("js/theme.js").is_file());
    assert!(destination.join("js/filtered-select.js").is_file());
    assert!(destination.join("static/admin/js/theme.js").is_file());
    assert!(destination.join("static/admin/js/htmx.min.js").is_file());
    assert!(destination.join("static/admin/js/htmx.min.js.gz").is_file());
    assert!(destination
        .join("static/admin/js/filtered-select.js")
        .is_file());
    assert!(!destination.join("static/auth/css/admin.min.css").exists());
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

    let resp = reqwest::get(ctx.url("/js/theme.js")).await.unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("prefers-color-scheme: dark"));
    assert!(body.contains("data-theme-toggle"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn static_assets_support_conditional_requests(ctx: &mut TestContext) {
    let client = reqwest::Client::new();
    let resp = client.get(ctx.url("/js/theme.js")).send().await.unwrap();
    assert!(resp.status().is_success());
    let etag = resp
        .headers()
        .get(ETAG.as_str())
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let last_modified = resp
        .headers()
        .get(LAST_MODIFIED.as_str())
        .map(|value| value.to_str().unwrap().to_owned());
    assert!(etag.starts_with('"') && etag.ends_with('"'));
    assert_eq!(
        resp.headers().get(VARY.as_str()).unwrap(),
        "accept-encoding"
    );

    let resp = client
        .get(ctx.url("/js/theme.js"))
        .header(IF_NONE_MATCH.as_str(), etag)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), reqwest::StatusCode::NOT_MODIFIED);
    assert_eq!(
        resp.headers().get(VARY.as_str()).unwrap(),
        "accept-encoding"
    );
    assert!(resp.bytes().await.unwrap().is_empty());

    let resp = client
        .get(ctx.url("/js/theme.js"))
        .header(IF_NONE_MATCH.as_str(), "\"other\"")
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());

    if let Some(last_modified) = last_modified {
        let resp = client
            .get(ctx.url("/js/theme.js"))
            .header(IF_MODIFIED_SINCE.as_str(), last_modified)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), reqwest::StatusCode::NOT_MODIFIED);
    }
}

#[test_context(TestContext)]
#[tokio::test]
async fn core_static_assets_support_gzip(ctx: &mut TestContext) {
    let resp = reqwest::Client::new()
        .get(ctx.url("/css/pico.min.css"))
        .header(ACCEPT_ENCODING, "gzip")
        .send()
        .await
        .unwrap();

    assert!(resp.status().is_success());
    assert_eq!(resp.headers().get(CONTENT_ENCODING).unwrap(), "gzip");
}

#[test_context(TestContext)]
#[tokio::test]
async fn unknown_static_path_returns_404(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/missing-asset.css")).await.unwrap();

    assert_eq!(resp.status(), reqwest::StatusCode::NOT_FOUND);
}

#[cfg(feature = "admin")]
#[test_context(TestContext)]
#[tokio::test]
async fn admin_static_assets_are_served_from_their_namespace(ctx: &mut TestContext) {
    for path in [
        "/static/admin/css/admin.min.css",
        "/static/admin/css/pico.min.css",
        "/static/admin/css/base.min.css",
        "/static/admin/css/filtered-select.min.css",
    ] {
        let resp = reqwest::get(ctx.url(path)).await.unwrap();

        assert!(resp.status().is_success(), "{path}");
        assert_eq!(
            resp.headers().get(CONTENT_TYPE.as_str()).unwrap(),
            "text/css"
        );
    }

    let resp = reqwest::get(ctx.url("/static/admin/css/admin.min.css"))
        .await
        .unwrap();
    assert!(resp.text().await.unwrap().contains("admin-listing"));

    let resp = reqwest::get(ctx.url("/static/admin/js/theme.js"))
        .await
        .unwrap();
    assert!(resp.status().is_success());

    let resp = reqwest::get(ctx.url("/static/admin/js/htmx.min.js"))
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert!(resp.text().await.unwrap().contains("htmx"));

    let resp = reqwest::get(ctx.url("/static/admin/js/filtered-select.js"))
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert!(resp.text().await.unwrap().contains("data-filtered-select"));

    let resp = reqwest::Client::new()
        .get(ctx.url("/static/admin/css/admin.min.css"))
        .header(ACCEPT_ENCODING, "gzip")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.headers().get(CONTENT_ENCODING).unwrap(), "gzip");

    let resp = reqwest::get(ctx.url("/static/auth/css/admin.min.css"))
        .await
        .unwrap();
    assert_eq!(resp.status(), reqwest::StatusCode::NOT_FOUND);
}

#[cfg(not(feature = "admin"))]
#[test_context(TestContext)]
#[tokio::test]
async fn unregistered_app_assets_are_not_served(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/static/admin/css/admin.min.css"))
        .await
        .unwrap();

    assert_eq!(resp.status(), reqwest::StatusCode::NOT_FOUND);
}
