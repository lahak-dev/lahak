use crate::common::TestContext;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn index_works(ctx: &mut TestContext) {
    let resp = reqwest::get(format!("{}/", ctx.url)).await.unwrap();

    let status = resp.status();
    let body = resp.text().await.unwrap();

    assert!(status.is_success());
    assert!(body.contains("Hello world!"));
}
