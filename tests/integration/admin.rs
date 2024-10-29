use crate::common::{create_fake_user, get_client, get_login_response, TestContext};
use reqwest::redirect::Policy;
use test_context::test_context;

async fn get_admin_page(
    client: &reqwest::Client,
    ctx: &TestContext,
    admin_sub_url: Option<&str>,
) -> reqwest::Response {
    let url = match admin_sub_url {
        Some(sub_url) => format!("{}/{}", ctx.settings.application.admin_url, sub_url),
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
async fn test_admin_index_page(ctx: &mut TestContext) {
    // anonumous user should not be able to access the admin page
    let client = get_client(true, Some(Policy::none()));
    let resp = get_admin_page(&client, ctx, None).await;
    let status = resp.status();
    assert!(status.is_redirection());

    // A superuser should be able to access the admin page, with models visible
    // even if is_admin is false
    let user = create_fake_user(ctx, false, true).await;
    let resp = get_login_response(&client, ctx, &user).await;
    assert!(resp.status().is_redirection()); // means successfull login

    let resp = get_admin_page(&client, ctx, None).await;
    assert!(&resp.status().is_success());
    let body = resp.text().await.unwrap();
    assert!(&body.contains("/user"));
    assert!(&body.contains("/group"));
}
