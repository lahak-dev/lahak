use fake::faker::internet::en::{Password, SafeEmail, Username};
use fake::Fake;
use lahak::tower_sessions_sqlx_store::PostgresStore;
use lahak_demo::auth::backend::DatabaseBackend;
use lahak_demo::auth::models::Permission;
use lahak_demo::core::configuration::{get_configuration, Settings};
use lahak_demo::core::db::{get_db_conn, ConnOpts};
use lahak_demo::core::mail::{Inbox, Mailers};
use lahak_demo::core::telemetry::{get_subscriber, init_subscriber};
use lahak_demo::register_apps;
use lahak_demo::{auth::models::User, core::configuration::settings::DatabaseSettings};
use reqwest::{redirect::Policy, Client};
use scraper::{Html, Selector};
use sqlx::PgPool;
use std::{net::SocketAddr, path::PathBuf, sync::Once};
use test_context::AsyncTestContext;
use tokio::task::JoinHandle;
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
    pub db_pool: PgPool,
    pub mailers: Mailers,
    pub inbox: Inbox,
    server_handle: JoinHandle<()>,
}

impl TestContext {
    /// Get the full url for the test server's host and port
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.url)
    }
}

impl AsyncTestContext for TestContext {
    async fn setup() -> TestContext {
        let settings = get_tests_configuration();
        let db_pool = configure_database(&settings).await;
        let (url, server_handle, mailers, inbox) = spawn_test_app_with_mailers(&settings).await;
        TestContext {
            url,
            settings,
            db_pool,
            mailers,
            inbox,
            server_handle,
        }
    }

    /// Tears down the tests by closing connections to the db and dropping it
    async fn teardown(self) {
        drop_test_database(&self.settings.database, self.db_pool, self.server_handle).await;
    }
}

/// Build a test context whose application includes extra registrations.
pub async fn test_context_with_registrations(
    configure: impl FnOnce(&mut Vec<lahak_demo::core::app::AppRegistration>),
) -> TestContext {
    let settings = get_tests_configuration();
    let db_pool = configure_database(&settings).await;
    let mut registrations = register_apps(&settings);
    configure(&mut registrations);
    let (url, server_handle, mailers, inbox) =
        spawn_test_app_with_registrations_and_mailers(&settings, &registrations).await;
    TestContext {
        url,
        settings,
        db_pool,
        mailers,
        inbox,
        server_handle,
    }
}

/// Get the configuartion for the application, ovveriding some settings for the tests
pub fn get_tests_configuration() -> Settings {
    TRACING.call_once(init_tracing);
    let config_path = test_config_path();
    let mut c = get_configuration(&config_path).expect("Failed to read configuration");
    c.application.port = 0; // random OS port
    c.application.host = "127.0.0.1".into();
    c.database.database_name = Uuid::new_v4().to_string();
    c.i18n.language = "en-US".into();
    c.i18n.direction = "ltr".into();
    c.i18n.supported_languages = vec!["en-US".into(), "he".into()];
    c
}

/// Developers commonly set LAHAK_SETTINGS relative to the workspace root.
fn test_config_path() -> Option<PathBuf> {
    let path = std::env::var_os("LAHAK_SETTINGS").map(PathBuf::from)?;
    if path.is_absolute() || path.exists() {
        return Some(path);
    }

    let workspace_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(&path);
    Some(if workspace_path.exists() {
        workspace_path
    } else {
        path
    })
}

/// Spawn the axum app with the desired configuration, returns the
/// URL for the launched host and a handle to the server task.
///
/// Email is captured in memory so tests can inspect messages when needed.
pub async fn spawn_test_app_with_mailers(
    configuration: &Settings,
) -> (String, JoinHandle<()>, Mailers, Inbox) {
    let registrations = register_apps(configuration);
    spawn_test_app_with_registrations_and_mailers(configuration, &registrations).await
}

/// Spawn the axum app with explicit app registrations.
pub async fn spawn_test_app_with_registrations(
    configuration: &Settings,
    registrations: &[lahak_demo::core::app::AppRegistration],
) -> (String, JoinHandle<()>) {
    let (url, server_handle, _mailers, _inbox) =
        spawn_test_app_with_registrations_and_mailers(configuration, registrations).await;
    (url, server_handle)
}

async fn spawn_test_app_with_registrations_and_mailers(
    configuration: &Settings,
    registrations: &[lahak_demo::core::app::AppRegistration],
) -> (String, JoinHandle<()>, Mailers, Inbox) {
    let (mailers, inbox) = Mailers::memory("Lahak Tests <tests@example.com>")
        .expect("test mailer configuration must be valid");
    let (listener, app, _) =
        lahak::build_application_with_mailers(configuration, registrations, mailers.clone()).await;
    let port = listener.local_addr().unwrap().port();

    let server_handle = tokio::spawn(async move {
        lahak::axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    (
        format!("http://127.0.0.1:{port}"),
        server_handle,
        mailers,
        inbox,
    )
}

/// Spawn the axum app without returning the test email inbox.
pub async fn spawn_test_app(configuration: &Settings) -> (String, JoinHandle<()>) {
    let (url, server_handle, _mailers, _inbox) = spawn_test_app_with_mailers(configuration).await;
    (url, server_handle)
}

/// Close test connections and drop the per-test database.
pub async fn drop_test_database(
    config: &DatabaseSettings,
    db_pool: PgPool,
    server_handle: JoinHandle<()>,
) {
    db_pool.close().await;
    server_handle.abort();
    let _ = server_handle.await;

    let db_conn = get_db_conn(config, ConnOpts::WithoutDB).await;
    sqlx::query(
        r#"
            SELECT pg_terminate_backend(pg_stat_activity.pid)
            FROM pg_stat_activity
            WHERE pg_stat_activity.datname = $1
              AND pid <> pg_backend_pid();
        "#,
    )
    .bind(&config.database_name)
    .execute(&db_conn)
    .await
    .expect("Failed to close database connections");

    let sql = format!(r#"DROP DATABASE "{}""#, config.database_name);
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(&db_conn)
        .await
        .expect("Failed to drop database");
    db_conn.close().await;
}

/// Configures and sets up a new db for the test
pub async fn configure_database(settings: &Settings) -> PgPool {
    let config = &settings.database;
    let db_conn = get_db_conn(config, ConnOpts::WithoutDB).await;

    let sql = format!(r#"CREATE DATABASE "{}""#, config.database_name);
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(&db_conn)
        .await
        .expect("Failed to create database");

    let db_conn = get_db_conn(config, ConnOpts::WithDB).await;
    let registrations = register_apps(settings);
    lahak_demo::core::migrations::run_migrations(&db_conn, &registrations)
        .await
        .unwrap();
    let session_store = PostgresStore::new(db_conn.clone());
    session_store.migrate().await.unwrap();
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
        DatabaseBackend::new(ctx.db_pool.clone())
            .add_permissions(user.id, permissions)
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
    authentication_token_from_body(&body)
}

pub(crate) fn authentication_token_from_body(body: &str) -> String {
    let document = Html::parse_document(body);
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
