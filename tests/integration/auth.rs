use std::collections::HashMap;

use crate::common::TestContext;
use lahak::auth::models::User;

use fake::{
    faker::internet::en::{Password, SafeEmail, Username},
    Fake,
};
use reqwest::{redirect::Policy, Client, StatusCode};
use scraper::{Html, Selector};
use test_context::test_context;

const LOGIN_URL: &str = "/auth/login";

async fn get_authentication_token(client: &Client, ctx: &mut TestContext, url: &str) -> String {
    let get_resp = client.get(ctx.url(url)).send().await.unwrap();
    let body = get_resp.text().await.unwrap();
    let document = Html::parse_document(&body);
    let selector = Selector::parse(r#"input[name="authentication_token"]"#).unwrap();
    let input = document.select(&selector).next().unwrap();
    input.value().attr("value").unwrap().to_owned()
}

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
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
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

    let username = Username().fake::<String>();
    let password = Password(4..20).fake::<String>();

    form.insert("username", &username);
    form.insert("password", &password);

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .expect("Could not send post form");

    let status = resp.status();
    let body = resp.text().await.unwrap();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("alert-error"));
    assert!(body.contains("username"));
    assert!(body.contains("password"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_success(ctx: &mut TestContext) {
    let username = Username().fake::<String>();
    let password = Password(4..20).fake::<String>();
    let email = SafeEmail().fake::<String>();

    // create the user
    User::create(
        &ctx.db_pool,
        &username,
        &email,
        &password,
        false,
        false,
        true,
    )
    .await
    .unwrap();

    let client = reqwest::Client::builder()
        .cookie_store(true)
        .redirect(Policy::none())
        .build()
        .unwrap();

    let token = get_authentication_token(&client, ctx, LOGIN_URL).await;
    let form = [
        ("authentication_token", token),
        ("username", username),
        ("password", password),
    ];

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .expect("Could not send post form");

    let status = resp.status();
    let location = resp.headers().get("Location").unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(location, "/")
}
