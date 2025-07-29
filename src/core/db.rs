use sqlx::migrate::Migrator;
use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

use super::configuration::settings::DatabaseSettings;

#[derive(PartialEq)]
pub enum ConnOpts {
    WithDB,
    WithoutDB,
}

/// Returns a Pool based on the database config
pub async fn get_db_conn(db_settings: &DatabaseSettings, with_db: ConnOpts) -> PgPool {
    let conn = PgConnectOptions::new()
        .host(&db_settings.host)
        .port(db_settings.port)
        .username(&db_settings.username)
        .password(&db_settings.password)
        .database(if with_db == ConnOpts::WithDB {
            &db_settings.database_name
        } else {
            "postgres"
        })
        .to_owned();

    PgPoolOptions::new()
        .max_connections(16)
        .connect_with(conn)
        .await
        .expect("Failed to create database connection pool")
}

pub static MIGRATOR: Migrator = sqlx::migrate!(); // defaults to "./migrations"
