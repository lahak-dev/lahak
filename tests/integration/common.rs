use std::ops::DerefMut;

use deadpool_postgres::Pool;
use lahak::core::configuration::settings::DatabaseSettings;
use lahak::core::configuration::{get_configuration, Settings};
use lahak::core::db::{get_db_conn, ConnOpts};
use lahak::core::telemetry::{get_subscriber, init_subscriber};
use lahak::server::get_listener_and_application;
use once_cell::sync::Lazy;
use test_context::AsyncTestContext;
use uuid::Uuid;

static TRACING: Lazy<()> = Lazy::new(|| {
    let filter = if std::env::var("TEST_LOG").is_ok() {
        "debug"
    } else {
        ""
    };
    let subscriber = get_subscriber(filter.into());
    init_subscriber(subscriber);
});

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
        let url = spawn_test_app(&settings).await;
        let db_pool = configure_database(&settings.database).await;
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
    Lazy::force(&TRACING);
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
