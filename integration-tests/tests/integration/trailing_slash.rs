use crate::common::{get_client, TestContext};
use reqwest::{header::LOCATION, redirect::Policy, StatusCode};
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn appends_a_trailing_slash_when_registered(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let resp = client.get(ctx.url("/health-check/")).send().await.unwrap();

    assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(resp.headers()[LOCATION], "/health-check");
}

#[cfg(feature = "admin")]
#[test_context(TestContext)]
#[tokio::test]
async fn removes_a_trailing_slash_when_registered(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let resp = client.get(ctx.url("/admin/")).send().await.unwrap();

    assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(resp.headers()[LOCATION], "/admin");
}

#[cfg(feature = "admin")]
#[test_context(TestContext)]
#[tokio::test]
async fn fixes_the_trailing_slash_of_nested_routes(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let resp = client.get(ctx.url("/admin/user")).send().await.unwrap();

    assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(resp.headers()[LOCATION], "/admin/user/");
}

#[test_context(TestContext)]
#[tokio::test]
async fn preserves_the_query_string_when_redirecting(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let resp = client
        .get(ctx.url("/health-check/?page=2"))
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(resp.headers()[LOCATION], "/health-check?page=2");
}

#[test_context(TestContext)]
#[tokio::test]
async fn leaves_unknown_paths_not_found(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));

    let resp = client.get(ctx.url("/missing/")).send().await.unwrap();

    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}
