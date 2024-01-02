mod common;

use crate::common::TestContext;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn health_check_works(ctx: &mut TestContext) {
    let resp = reqwest::get(format!("{}/health-check", ctx.address))
        .await
        .unwrap();

    let status = resp.status();
    let body = resp.text().await.unwrap();

    assert!(status.is_success());
    assert!(body.is_empty());
}
