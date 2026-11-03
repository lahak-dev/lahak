use std::collections::HashMap;

use crate::common::{
    create_fake_user, get_authentication_token, get_client, get_login_response, FakeUser,
    TestContext, LOGIN_URL,
};

use reqwest::redirect::Policy;
use reqwest::StatusCode;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_get_works(ctx: &mut TestContext) {
    let resp = reqwest::get(ctx.url("/auth/login")).await.unwrap();

    let status = resp.status();
    let body = resp.text().await.unwrap();

    assert!(status.is_success());
    assert!(!body.is_empty());

    assert!(body.contains("username"));
    assert!(body.contains("password"));
    assert!(body.contains("authentication_token"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_invalid_fails(ctx: &mut TestContext) {
    // no username or password in the posted form
    let client = get_client(true, None);
    let token = get_authentication_token(&client, ctx, LOGIN_URL).await;

    let mut form = HashMap::new();
    form.insert("authentication_token", &token);

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .expect("Failed to execute request");

    let status = resp.status();
    let body = resp.text().await.unwrap();

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!body.is_empty());

    let user = FakeUser::fake();
    let resp = get_login_response(&client, ctx, &user).await;

    let status = resp.status();
    let body = resp.text().await.unwrap();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("alert-error"));
    assert!(body.contains("username"));
    assert!(body.contains("password"));
    assert!(body.contains("Login failed, wrong username or password"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn invalid_htmx_login_redisplays_form_with_errors(ctx: &mut TestContext) {
    let client = get_client(true, None);
    let token = get_authentication_token(&client, ctx, LOGIN_URL).await;
    let user = FakeUser::fake();
    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("username", user.username);
    form.insert("password", user.password);

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .header("HX-Request", "true")
        .form(&form)
        .send()
        .await
        .expect("Failed to execute request");

    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.text().await.unwrap();
    assert!(body.contains("<form"));
    assert!(body.contains("alert-error"));
    assert!(body.contains("username"));
    assert!(body.contains("password"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_success(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&client, ctx, &user).await;

    let status = resp.status();
    let location = resp.headers().get("Location").unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(location, "/")
}
