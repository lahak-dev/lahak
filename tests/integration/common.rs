use std::ops::DerefMut;

use deadpool_postgres::Pool;
use fake::{
    faker::internet::en::{Password, SafeEmail, Username},
    Fake,
};
use lahak::core::db::{get_db_conn, ConnOpts};
use lahak::core::telemetry::{get_subscriber, init_subscriber};
use lahak::server::get_listener_and_application;
use lahak::{
    auth::models::Permission,
    core::configuration::{get_configuration, Settings},
};
use lahak::{auth::models::User, core::configuration::settings::DatabaseSettings};
use reqwest::{redirect::Policy, Client};
use scraper::{Html, Selector};
use std::sync::Once;
use test_context::AsyncTestContext;
use uuid::Uuid;

pub(crate) const LOGIN_URL: &str = "/auth/login";

static TRACING: Once = Once::new();

fn init_tracing() {
    let filter = if std::env::var("TEST_LOG").is_ok() {
        "debug"
    } else {
        ""
    };
    let subscriber = get_subscriber(filter.into());
    init_subscriber(subscriber);
}

pub struct TestContext {
    pub url: String,
    pub settings: Settings,
    pub db_pool: Pool,
}

impl TestContext {
    /// Get the full url for the test server's host and port
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", &self.url)
    }
}

impl AsyncTestContext for TestContext {
    async fn setup() -> TestContext {
        let settings = get_tests_configuration();
        let db_pool = configure_database(&settings.database).await;
        let url = spawn_test_app(&settings).await;
        TestContext {
            url,
            settings,
            db_pool,
        }
    }

    /// Tears down the tests by closing connections to the db and dropping it
    async fn teardown(self) {
        let config = &self.settings.database;
        let db_conn = get_db_conn(config, ConnOpts::WithoutDB).await;
        let client = db_conn
            .get()
            .await
            .expect("Cannot get a client for the connection");
        // disconnect all connections to the test db
        let stmt = format!(
            r#"
                SELECT pg_terminate_backend(pg_stat_activity.pid)
                FROM pg_stat_activity
                WHERE pg_stat_activity.datname = '{}'
                  AND pid <> pg_backend_pid();
            "#,
            config.database_name
        );
        client
            .execute(&stmt, &[])
            .await
            .expect("Failed to close database connections");

        client
            .execute(
                &format!(r#"DROP DATABASE "{}";"#, config.database_name),
                &[],
            )
            .await
            .expect("Failed to drop database");
    }
}

/// Get the configuartion for the application, ovveriding some settings for the tests
pub fn get_tests_configuration() -> Settings {
    TRACING.call_once(init_tracing);
    let mut c = get_configuration(&None).expect("Failed to read configuration");
    c.application.port = 0; // random OS port
    c.application.host = "127.0.0.1".into();
    c.database.database_name = Uuid::new_v4().to_string();
    c
}

/// Spawn the axum app with the desired configuration, returns the
/// URL for the launched host
pub async fn spawn_test_app(configuration: &Settings) -> String {
    let (listener, app, _) = get_listener_and_application(configuration).await;
    let port = listener.local_addr().unwrap().port();

    tokio::spawn(async move {
        axum::serve(listener, app.into_make_service())
            .await
            .unwrap();
    });

    format!("http://127.0.0.1:{port}")
}

mod embedded {
    use refinery::embed_migrations;
    embed_migrations!();
}

/// Configures and sets up a new db for the test
async fn configure_database(config: &DatabaseSettings) -> Pool {
    let mut db_conn = get_db_conn(config, ConnOpts::WithoutDB).await;
    let client = db_conn
        .get()
        .await
        .expect("Cannot get a client for the connection");

    client
        .execute(
            &*format!(r#"CREATE DATABASE "{}";"#, config.database_name),
            &[],
        )
        .await
        .expect("Failed to create database");

    db_conn = get_db_conn(config, ConnOpts::WithDB).await;
    let mut conn = db_conn.get().await.unwrap();
    let client = conn.deref_mut().deref_mut();
    embedded::migrations::runner()
        .run_async(client)
        .await
        .unwrap();

    db_conn
}

#[derive(Default)]
pub struct FakeUser {
    pub username: String,
    pub password: String,
    pub email: String,
}

impl FakeUser {
    pub(crate) fn fake() -> Self {
        Self {
            username: Username().fake(),
            password: Password(4..20).fake(),
            email: SafeEmail().fake(),
        }
    }
}

/// Create a new user in the db, retuning username, password (unhashed) and email
pub async fn create_fake_user(
    ctx: &mut TestContext,
    is_admin: bool,
    is_superuser: bool,
    permissions: Option<&[Permission]>,
) -> FakeUser {
    let fake_user = FakeUser::fake();

    // create the user
    let user = User::create(
        &ctx.db_pool,
        &fake_user.username,
        &fake_user.email,
        &fake_user.password,
        is_admin,
        is_superuser,
        true,
    )
    .await
    .unwrap();

    if let Some(permissions) = permissions {
        user.add_permissions(&ctx.db_pool, permissions)
            .await
            .unwrap();
    }

    fake_user
}

pub(crate) fn get_client(cookie_store: bool, redirect_policy: Option<Policy>) -> Client {
    let mut builder = Client::builder();
    if cookie_store {
        builder = builder.cookie_store(true);
    }
    if let Some(policy) = redirect_policy {
        builder = builder.redirect(policy);
    }
    builder.build().unwrap()
}

pub(crate) async fn get_authentication_token(
    client: &Client,
    ctx: &mut TestContext,
    url: &str,
) -> String {
    let get_resp = client.get(ctx.url(url)).send().await.unwrap();
    let body = get_resp.text().await.unwrap();
    let document = Html::parse_document(&body);
    let selector = Selector::parse(r#"input[name="authentication_token"]"#).unwrap();
    let input = document.select(&selector).next().unwrap();
    input.value().attr("value").unwrap().to_owned()
}

pub(crate) async fn get_login_response(
    client: &Client,
    ctx: &mut TestContext,
    user: &FakeUser,
) -> reqwest::Response {
    let token = get_authentication_token(client, ctx, LOGIN_URL).await;
    let mut form = std::collections::HashMap::new();

    form.insert("authentication_token", &token);
    form.insert("username", &user.username);
    form.insert("password", &user.password);
    client
        .post(ctx.url(LOGIN_URL))
        .form(&form)
        .send()
        .await
        .expect("Could not send post form")
}
