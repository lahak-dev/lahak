use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use tokio_postgres::NoTls;

use super::configuration::settings::DatabaseSettings;

#[derive(PartialEq)]
pub enum ConnOpts {
    WithDB,
    WithoutDB,
}

/// Returns a Pool based on the database config
pub async fn get_db_conn(db_settings: &DatabaseSettings, with_db: ConnOpts) -> Pool {
    let mut pg_config = tokio_postgres::Config::new();
    pg_config.host(&db_settings.host);
    pg_config.port(db_settings.port);
    pg_config.user(&db_settings.username);
    pg_config.password(&db_settings.password);
    if with_db == ConnOpts::WithDB {
        pg_config.dbname(&db_settings.database_name);
    } else {
        pg_config.dbname("postgres");
    }

    let mgr_config = ManagerConfig {
        recycling_method: RecyclingMethod::Fast,
    };

    // TODO take into account db_settings.require_tls
    let mgr = Manager::from_config(pg_config, NoTls, mgr_config);
    Pool::builder(mgr).max_size(16).build().unwrap()
}
