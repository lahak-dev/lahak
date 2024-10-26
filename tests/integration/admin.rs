use std::collections::HashMap;

use crate::common::{
    create_fake_user, get_authentication_token, CreatedUser, TestContext, LOGIN_URL,
};
use reqwest::{Client, StatusCode};
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn test_admin_index_page(ctx: &mut TestContext) {
    // anonumous user should not be able to access the admin page
    let client = Client::builder().cookie_store(true).build().unwrap();

    let resp = client
        .get(ctx.url(ctx.settings.application.admin_url.as_str()))
        .send()
        .await
        .expect("Failed to execute request");
    let status = resp.status();
    assert_eq!(status, StatusCode::OK);

    // A superuser should be able to access the admin page, with models visible
    // even if is_admin is false
    let CreatedUser {
        username,
        password,
        email: _email,
    } = create_fake_user(ctx, false, true).await;
}
