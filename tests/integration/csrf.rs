use std::collections::HashMap;

use crate::common::{get_authentication_token, get_client, TestContext, LOGIN_URL};
use reqwest::StatusCode;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_sets_csrf_cookie_and_form_token(ctx: &mut TestContext) {
    let client = get_client(true, None);
    let response = client.get(ctx.url(LOGIN_URL)).send().await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert!(response
        .headers()
        .get_all("set-cookie")
        .iter()
        .any(|cookie| cookie.to_str().unwrap().starts_with("Csrf_Token=")));

    let body = response.text().await.unwrap();
    assert!(body.contains(r#"name="authentication_token""#));
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_rejects_tampered_csrf_token(ctx: &mut TestContext) {
    let client = get_client(true, None);
    let _ = get_authentication_token(&client, ctx, LOGIN_URL).await;

    let mut form = HashMap::new();
    form.insert("authentication_token", "tampered-token");
    form.insert("username", "user");
    form.insert("password", "password");

    let response = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_rejects_csrf_token_without_matching_cookie(ctx: &mut TestContext) {
    let token_client = get_client(true, None);
    let token = get_authentication_token(&token_client, ctx, LOGIN_URL).await;
    let client_without_cookie = get_client(false, None);

    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("username", "user".to_owned());
    form.insert("password", "password".to_owned());

    let response = client_without_cookie
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_rejects_missing_csrf_form_token(ctx: &mut TestContext) {
    let client = get_client(true, None);
    let _ = get_authentication_token(&client, ctx, LOGIN_URL).await;

    let mut form = HashMap::new();
    form.insert("username", "user");
    form.insert("password", "password");

    let response = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
