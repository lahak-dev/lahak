use crate::common::TestContext;
use lahak::auth::models::User;

use fake::{
    faker::internet::en::{Password, SafeEmail, Username},
    Fake,
};
use reqwest::{redirect::Policy, StatusCode};
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_get_works(ctx: &mut TestContext) {
    let resp = reqwest::get(format!("{}/auth/login", ctx.url))
        .await
        .unwrap();

    let status = resp.status();
    let body = resp.text().await.unwrap();

    assert!(status.is_success());
    assert!(!body.is_empty());

    assert!(body.contains("username"));
    assert!(body.contains("password"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_invalid_fails(ctx: &mut TestContext) {
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{}/auth/login", ctx.url))
        .send()
        .await
        .expect("Failed to execute request");

    let status = resp.status();
    let body = resp.text().await.unwrap();

    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(!body.is_empty());

    let data = [
        ("username", Username().fake::<String>()),
        ("password", Password(4..20).fake::<String>()),
    ];

    let resp = client
        .post(format!("{}/auth/login", ctx.url))
        .form(&data)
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

    let data = [("username", username), ("password", password)];

    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .build()
        .unwrap();
    let resp = client
        .post(format!("{}/auth/login", ctx.url))
        .form(&data)
        .send()
        .await
        .expect("Could not send post form");

    let status = resp.status();
    let location = resp.headers().get("Location").unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(location, "/")
}
