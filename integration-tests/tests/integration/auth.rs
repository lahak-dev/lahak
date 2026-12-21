use std::collections::HashMap;

use crate::common::{
    authentication_token_from_body, create_fake_user, get_authentication_token, get_client,
    get_login_response, FakeUser, TestContext, LOGIN_URL,
};

use reqwest::redirect::Policy;
use reqwest::StatusCode;
use scraper::{Html, Selector};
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

    let document = Html::parse_document(&body);
    let title_selector = Selector::parse("title").unwrap();
    let title: String = document
        .select(&title_selector)
        .next()
        .unwrap()
        .text()
        .collect();
    assert_eq!(
        title,
        format!(
            "\u{2068}Login\u{2069} :: \u{2068}{}\u{2069}",
            ctx.settings.application.site_name
        )
    );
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
async fn repeated_failed_logins_are_rate_limited(ctx: &mut TestContext) {
    let client = get_client(true, None);
    let user = FakeUser::fake();

    for _ in 0..10 {
        let resp = get_login_response(&client, ctx, &user).await;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    let resp = get_login_response(&client, ctx, &user).await;
    assert_eq!(resp.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(resp.headers().get("retry-after").is_some());
    let body = resp.text().await.unwrap();
    assert!(!body.contains(&user.username), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn failed_login_does_not_reflect_the_submitted_password(ctx: &mut TestContext) {
    let client = get_client(true, None);
    let token = get_authentication_token(&client, ctx, LOGIN_URL).await;
    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("username", "definitely-not-a-user".to_owned());
    form.insert("password", "unique-secret-value".to_owned());

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    let body = resp.text().await.unwrap();
    assert!(!body.contains("unique-secret-value"), "{body}");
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
    assert_eq!(location, "/");

    let last_login_recorded: bool =
        sqlx::query_scalar("SELECT last_login IS NOT NULL FROM lahak_users WHERE username = $1")
            .bind(&user.username)
            .fetch_one(&ctx.db_pool)
            .await
            .unwrap();
    assert!(last_login_recorded, "login should record last_login");
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_persists_across_requests(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection());

    let resp = client.get(ctx.url("/")).send().await.unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(
        body.contains(&user.username),
        "expected the logged-in username in the page: {body}"
    );
}

#[test_context(TestContext)]
#[tokio::test]
async fn logout_clears_the_session(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection());

    let resp = client.get(ctx.url("/auth/logout")).send().await.unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    let authentication_token = authentication_token_from_body(&body);

    let resp = client
        .post(ctx.url("/auth/logout"))
        .form(&[("authentication_token", authentication_token.as_str())])
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers()["Location"], "/auth/login?logged_out=true");
    assert!(resp.headers().get("clear-site-data").is_some());

    let resp = client
        .get(ctx.url("/auth/login?logged_out=true"))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("You have been logged out"), "{body}");

    let resp = client.get(ctx.url("/")).send().await.unwrap();
    let body = resp.text().await.unwrap();
    assert!(!body.contains(&user.username));
    assert!(body.contains("/auth/login"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn changing_the_password_invalidates_existing_sessions(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection());

    sqlx::query("UPDATE lahak_users SET password_hash = $1 WHERE username = $2")
        .bind(djangohashers::make_password("a-brand-new-password"))
        .bind(&user.username)
        .execute(&ctx.db_pool)
        .await
        .expect("failed to change the password");

    let resp = client.get(ctx.url("/")).send().await.unwrap();
    let body = resp.text().await.unwrap();
    assert!(!body.contains(&user.username));
    assert!(body.contains("/auth/login"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn inactive_users_cannot_log_in(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    sqlx::query("UPDATE lahak_users SET is_active = false WHERE username = $1")
        .bind(&user.username)
        .execute(&ctx.db_pool)
        .await
        .expect("failed to deactivate the user");

    let client = get_client(true, Some(Policy::none()));
    let resp = get_login_response(&client, ctx, &user).await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[test_context(TestContext)]
#[tokio::test]
async fn anonymous_pages_link_to_login_with_next(ctx: &mut TestContext) {
    let response = reqwest::get(ctx.url("/")).await.unwrap();
    let body = response.text().await.unwrap();

    assert!(body.contains("href=\"/auth/login?next=%2F\""), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_carries_a_safe_next_target(ctx: &mut TestContext) {
    let response = reqwest::get(ctx.url("/auth/login?next=%2Fhealth-check%3Fpage%3D2"))
        .await
        .unwrap();
    let body = response.text().await.unwrap();

    assert!(body.contains("name=\"next\""), "{body}");
    assert!(body.contains("value=\"/health-check?page=2\""), "{body}");
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_page_drops_an_unsafe_next_target(ctx: &mut TestContext) {
    let client = get_client(false, Some(Policy::none()));
    let response = client
        .get(ctx.url("/auth/login?next=https%3A%2F%2Fevil.example%2Fphish"))
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()["Location"], "/auth/login");
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_returns_to_the_next_page(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));
    let token =
        get_authentication_token(&client, ctx, "/auth/login?next=%2Fhealth-check%3Fpage%3D2").await;

    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("next", "/health-check?page=2".to_owned());
    form.insert("username", user.username);
    form.insert("password", user.password);

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers()["Location"], "/health-check?page=2");
}

#[test_context(TestContext)]
#[tokio::test]
async fn htmx_login_redirects_to_the_next_page(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));
    let token = get_authentication_token(&client, ctx, LOGIN_URL).await;

    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("next", "/health-check".to_owned());
    form.insert("username", user.username);
    form.insert("password", user.password);

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .header("HX-Request", "true")
        .form(&form)
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get("HX-Redirect").unwrap(), "/health-check");
}

#[test_context(TestContext)]
#[tokio::test]
async fn login_ignores_an_unsafe_next_target(ctx: &mut TestContext) {
    let user = create_fake_user(ctx, false, false, None).await;
    let client = get_client(true, Some(Policy::none()));
    let token = get_authentication_token(&client, ctx, LOGIN_URL).await;

    let mut form = HashMap::new();
    form.insert("authentication_token", token);
    form.insert("next", "https://evil.example/phish".to_owned());
    form.insert("username", user.username);
    form.insert("password", user.password);

    let resp = client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers()["Location"], "/");
}
