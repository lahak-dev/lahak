use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions, PgSslMode};

use super::configuration::settings::DatabaseSettings;

/// Whether a connection should select the configured application database.
#[derive(PartialEq)]
pub enum ConnOpts {
    /// Connect to the configured application database.
    WithDB,
    /// Connect to the `postgres` maintenance database.
    WithoutDB,
}

fn connect_options(db_settings: &DatabaseSettings, with_db: ConnOpts) -> PgConnectOptions {
    let ssl_mode = if db_settings.verify_tls {
        PgSslMode::VerifyFull
    } else if db_settings.require_tls {
        PgSslMode::Require
    } else {
        PgSslMode::Prefer
    };

    PgConnectOptions::new()
        .host(&db_settings.host)
        .port(db_settings.port)
        .username(&db_settings.username)
        .password(&db_settings.password)
        .database(if with_db == ConnOpts::WithDB {
            &db_settings.database_name
        } else {
            "postgres"
        })
        .ssl_mode(ssl_mode)
        .to_owned()
}

/// Attempts to create a Pool based on the database config.
pub async fn try_get_db_conn(
    db_settings: &DatabaseSettings,
    with_db: ConnOpts,
) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(16)
        .connect_with(connect_options(db_settings, with_db))
        .await
}

/// Returns a Pool based on the database config.
pub async fn get_db_conn(db_settings: &DatabaseSettings, with_db: ConnOpts) -> PgPool {
    try_get_db_conn(db_settings, with_db)
        .await
        .expect("Failed to create database connection pool")
}

#[cfg(test)]
mod tests {
    use sqlx::postgres::PgSslMode;

    use super::{connect_options, ConnOpts};
    use crate::configuration::settings::DatabaseSettings;

    #[test]
    fn tls_is_preferred_by_default() {
        let options = connect_options(&DatabaseSettings::default(), ConnOpts::WithDB);

        assert!(matches!(options.get_ssl_mode(), PgSslMode::Prefer));
    }

    #[test]
    fn require_tls_requires_an_encrypted_connection() {
        let settings = DatabaseSettings {
            require_tls: true,
            ..DatabaseSettings::default()
        };

        let options = connect_options(&settings, ConnOpts::WithDB);

        assert!(matches!(options.get_ssl_mode(), PgSslMode::Require));
    }

    #[test]
    fn verify_tls_uses_full_certificate_verification() {
        let settings = DatabaseSettings {
            require_tls: true,
            verify_tls: true,
            ..DatabaseSettings::default()
        };

        let options = connect_options(&settings, ConnOpts::WithDB);

        assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    }

    #[test]
    fn connection_without_database_uses_the_postgres_maintenance_database() {
        let options = connect_options(&DatabaseSettings::default(), ConnOpts::WithoutDB);

        assert_eq!(options.get_database(), Some("postgres"));
    }
}
