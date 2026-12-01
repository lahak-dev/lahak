use std::collections::HashMap;

use reqwest::{redirect::Policy, StatusCode};
use test_context::test_context;

use crate::common::{
    create_fake_user, get_authentication_token, get_client, get_login_response, FakeUser,
    TestContext,
};

const RESET_URL: &str = "/auth/password-reset";
const RESET_CONFIRM_URL: &str = "/auth/password-reset/confirm";

fn token_from_email(body: &str) -> String {
    let marker = "token=";
    let start = body
        .find(marker)
        .unwrap_or_else(|| panic!("reset email has no token: {body}"))
        + marker.len();
    body[start..]
        .split(|character: char| character.is_whitespace())
        .next()
        .expect("reset email has an empty token")
        .to_owned()
}

async fn request_password_reset(
    ctx: &mut TestContext,
    client: &reqwest::Client,
    email: &str,
) -> reqwest::Response {
    let token = get_authentication_token(client, ctx, RESET_URL).await;
    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("email", email.to_owned());

    client
        .post(ctx.url(RESET_URL))
        .form(&form)
        .send()
        .await
        .expect("failed to request password reset")
}

#[test_context(TestContext)]
#[tokio::test]
async fn password_reset_page_renders_the_request_form(ctx: &mut TestContext) {
    let response = reqwest::get(ctx.url(RESET_URL)).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert!(body.contains("name=\"email\""), "{body}");
    assert!(body.contains("name=\"authentication_token\""), "{body}");
    assert!(body.contains("Send reset link"), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn password_reset_sends_a_link_without_revealing_the_account(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, None);

    let response = request_password_reset(ctx, &client, &user.email).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert!(body.contains("If an account exists"), "{body}");

    assert_eq!(ctx.inbox.len(), 1);
    let message = &ctx.inbox.messages()[0];
    assert_eq!(message.to()[0].address(), user.email);
    assert_eq!(message.subject(), "Reset your password");
    assert!(message.body_contains("token="), "{}", message.text());
    assert!(message.body_contains("/auth/password-reset/confirm?token="));

    let response = request_password_reset(ctx, &client, "missing@example.com").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert!(body.contains("If an account exists"), "{body}");
    assert_eq!(ctx.inbox.len(), 1, "unknown emails must not send mail");
}

#[test_context(TestContext)]
#[tokio::test]
async fn password_reset_token_changes_the_password_once(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));

    let response = request_password_reset(ctx, &client, &user.email).await;
    assert_eq!(response.status(), StatusCode::OK);
    let token = token_from_email(ctx.inbox.messages()[0].text());

    let confirm_path = format!("{RESET_CONFIRM_URL}?token={token}");
    let authentication_token = get_authentication_token(&client, ctx, &confirm_path).await;

    let new_password = "a-new-secure-password";
    let mut form = HashMap::new();
    form.insert("authentication_token", authentication_token);
    form.insert("token", token.clone());
    form.insert("password", new_password.to_owned());
    form.insert("password_again", new_password.to_owned());

    let response = client
        .post(ctx.url(RESET_CONFIRM_URL))
        .form(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.text().await.unwrap();
    assert!(body.contains("Your password has been reset"), "{body}");

    let updated_user = FakeUser {
        username: user.username.clone(),
        email: user.email.clone(),
        password: new_password.to_owned(),
    };
    let new_client = get_client(true, Some(Policy::none()));
    let response = get_login_response(&new_client, ctx, &updated_user).await;
    assert!(
        response.status().is_redirection(),
        "new password should work"
    );

    let old_client = get_client(true, Some(Policy::none()));
    let response = get_login_response(&old_client, ctx, &user).await;
    assert_eq!(
        response.status(),
        StatusCode::UNAUTHORIZED,
        "old password must stop working"
    );

    let response = client
        .post(ctx.url(RESET_CONFIRM_URL))
        .form(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        StatusCode::BAD_REQUEST,
        "tokens are single use"
    );
    let body = response.text().await.unwrap();
    assert!(body.contains("invalid or has expired"), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn password_reset_tokens_are_stored_hashed(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, None);

    let response = request_password_reset(ctx, &client, &user.email).await;
    assert_eq!(response.status(), StatusCode::OK);
    let token = token_from_email(ctx.inbox.messages()[0].text());

    let stored: String = sqlx::query_scalar(
        "SELECT encode(token_hash, 'hex') FROM lahak_password_reset_tokens WHERE user_id = $1",
    )
    .bind(
        sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM lahak_users WHERE username = $1")
            .bind(&user.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap(),
    )
    .fetch_one(&ctx.db_pool)
    .await
    .unwrap();

    assert_ne!(stored, token);
    assert_eq!(stored.len(), 64);
}

#[test_context(TestContext)]
#[tokio::test]
async fn expired_password_reset_tokens_are_rejected(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, None);

    let response = request_password_reset(ctx, &client, &user.email).await;
    assert_eq!(response.status(), StatusCode::OK);
    let token = token_from_email(ctx.inbox.messages()[0].text());

    sqlx::query("UPDATE lahak_password_reset_tokens SET expires_at = now() - interval '1 minute'")
        .execute(&ctx.db_pool)
        .await
        .unwrap();

    let response = client
        .get(ctx.url(&format!("{RESET_CONFIRM_URL}?token={token}")))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = response.text().await.unwrap();
    assert!(body.contains("invalid or has expired"), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn password_reset_form_requires_matching_passwords(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, None);

    let response = request_password_reset(ctx, &client, &user.email).await;
    assert_eq!(response.status(), StatusCode::OK);
    let token = token_from_email(ctx.inbox.messages()[0].text());

    let confirm_path = format!("{RESET_CONFIRM_URL}?token={token}");
    let authentication_token = get_authentication_token(&client, ctx, &confirm_path).await;

    let mut form = HashMap::new();
    form.insert("authentication_token", authentication_token);
    form.insert("token", token);
    form.insert("password", "a-new-secure-password".to_owned());
    form.insert("password_again", "a-different-password".to_owned());

    let response = client
        .post(ctx.url(RESET_CONFIRM_URL))
        .form(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = response.text().await.unwrap();
    assert!(body.contains("Value must match the other field"), "{body}");
}
