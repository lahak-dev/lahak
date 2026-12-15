use crate::common::TestContext;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn index_works(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/")).await.unwrap();

    let status = resp.status();
    let body = resp.text().await.unwrap();

    assert!(status.is_success());
    assert!(body.contains("Hello world!"));
    assert!(body.contains("Hello") && body.contains("Lahak"));
    assert!(body.contains("src=\"/js/theme.js\""));
    assert!(body.contains("data-theme-toggle"));
}
