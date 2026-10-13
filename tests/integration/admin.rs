use crate::common::{create_fake_user, get_client, get_login_response, TestContext};
use lahak::auth::models::Permission;
use reqwest::{redirect::Policy, StatusCode};
use test_context::test_context;

async fn get_admin_page(
    client: &reqwest::Client,
    ctx: &TestContext,
    admin_sub_url: Option<&str>,
) -> reqwest::Response {
    let url = match admin_sub_url {
        Some(sub_url) => format!("{}/{}/", ctx.settings.application.admin_url, sub_url),
        None => ctx.settings.application.admin_url.clone(),
    };
    client
        .get(ctx.url(&url))
        .send()
        .await
        .expect("Failed to execute request")
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_index_page_anonymous(ctx: &mut TestContext) {
    // anonumous user should not be able to access the admin page
    let client = get_client(true, Some(Policy::none()));
    let resp = get_admin_page(&client, ctx, None).await;
    let status = resp.status();
    assert!(status.is_redirection());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_index_page_superuser(ctx: &mut TestContext) {
    // A superuser should be able to access the admin page, with models visible
    // even if is_admin is false
    let client = get_client(true, Some(Policy::none()));
    let user = create_fake_user(ctx, false, true, None).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection()); // means successfull login

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(&resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(&body.contains("/user"));
    assert!(&body.contains("/group"));
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_index_page_non_admin_user(ctx: &mut TestContext) {
    // Non admin user should not be able to access the admin page
    // even if having model permissions
    let client = get_client(true, Some(Policy::none()));
    let permissions = [Permission::from("user_view")];
    let user = create_fake_user(ctx, false, false, Some(&permissions)).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection()); // means successfull login

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(resp.status().is_redirection());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_perms(ctx: &mut TestContext) {
    // Admin user should to see just the models he has permissions for
    let client = get_client(true, Some(Policy::none()));
    let permissions = [Permission::from("user_view")];
    let user = create_fake_user(ctx, true, false, Some(&permissions)).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection()); // means successfull login

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(&resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(&body.contains("/user/"));

    // should not see the group model
    assert!(!&body.contains("/group/"));

    // should be able to access the user model
    let resp = get_admin_page(&client, ctx, Some("user")).await;
    assert!(&resp.status().is_success());

    // should not be able to access the group model
    let resp = get_admin_page(&client, ctx, Some("group")).await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_change_password_action_requires_change_permission(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let operator =
        create_fake_user(ctx, true, false, Some(&[Permission::from("user_change")])).await;
    let target_id: (uuid::Uuid,) = sqlx::query_as("SELECT id FROM users WHERE username = $1")
        .bind(&target.username)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!(
        "{}/user/{}",
        ctx.settings.application.admin_url, target_id.0
    );
    let resp = client.get(ctx.url(&edit_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    assert!(resp.text().await.unwrap().contains("change-password"));

    let password_url = format!("{edit_url}/change-password");
    let resp = client.get(ctx.url(&password_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(body.contains("name=\"password\""));
    assert!(body.contains("name=\"password_again\""));
    assert!(body.contains(&target.username));
    assert!(body.contains(&target.email));
    assert!(body.contains(&format!("href=\"{password_url}\"")));

    let mut password_form = std::collections::HashMap::new();
    password_form.insert("password", "new-password");
    password_form.insert("password_again", "new-password");
    let resp = client
        .post(ctx.url(&password_url))
        .form(&password_form)
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_redirection());
    let password_hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(target_id.0)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();
    assert!(djangohashers::check_password_tolerant(
        "new-password",
        &password_hash
    ));

    let no_permission = get_client(true, Some(Policy::none()));
    let viewer = create_fake_user(ctx, true, false, Some(&[Permission::from("user_view")])).await;
    let resp = get_login_response(&no_permission, ctx, &viewer).await;
    assert!(resp.status().is_redirection());
    let resp = no_permission
        .get(ctx.url(&password_url))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_delete(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let operator = create_fake_user(
        ctx,
        true,
        false,
        Some(&[
            Permission::from("user_change"),
            Permission::from("user_delete"),
        ]),
    )
    .await;
    let target_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = $1")
        .bind(&target.username)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();

    let resp = get_login_response(&client, ctx, &operator).await;
    assert!(resp.status().is_redirection());

    let edit_url = format!("{}/user/{target_id}", ctx.settings.application.admin_url);
    let edit_body = client
        .get(ctx.url(&edit_url))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(edit_body.contains(&format!("href=\"{edit_url}/delete\"")));

    let delete_url = format!("{edit_url}/delete");
    let resp = client.get(ctx.url(&delete_url)).send().await.unwrap();
    assert!(resp.status().is_success());
    let confirmation_body = resp.text().await.unwrap();
    assert!(confirmation_body.contains(&target.username));
    let still_exists: Option<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1")
        .bind(target_id)
        .fetch_optional(&ctx.db_pool)
        .await
        .unwrap();
    assert!(still_exists.is_some());

    let resp = client.post(ctx.url(&delete_url)).send().await.unwrap();
    assert!(resp.status().is_redirection());
    let deleted: Option<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1")
        .bind(target_id)
        .fetch_optional(&ctx.db_pool)
        .await
        .unwrap();
    assert!(deleted.is_none());
}

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_user_delete_requires_delete_permission(ctx: &mut TestContext) {
    let client = get_client(true, Some(Policy::none()));
    let target = create_fake_user(ctx, false, false, None).await;
    let viewer = create_fake_user(ctx, true, false, Some(&[Permission::from("user_view")])).await;
    let target_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = $1")
        .bind(&target.username)
        .fetch_one(&ctx.db_pool)
        .await
        .unwrap();

    let resp = get_login_response(&client, ctx, &viewer).await;
    assert!(resp.status().is_redirection());

    let delete_url = format!(
        "{}/user/{target_id}/delete",
        ctx.settings.application.admin_url
    );
    let resp = client.get(ctx.url(&delete_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let resp = client.post(ctx.url(&delete_url)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let still_exists: Option<uuid::Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1")
        .bind(target_id)
        .fetch_optional(&ctx.db_pool)
        .await
        .unwrap();
    assert!(still_exists.is_some());
}
