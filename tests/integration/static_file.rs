use crate::common::TestContext;
use axum::http::header::CONTENT_TYPE;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn static_file_handler_works(ctx: &mut TestContext) {
    let resp = reqwest::get(format!("{}/static/css/pico.min.css", ctx.url))
        .await
        .unwrap();

    let status = resp.status();

    assert!(status.is_success());
    assert_eq!(
        resp.headers().get(CONTENT_TYPE.as_str()).unwrap(),
        "text/css"
    );
}
