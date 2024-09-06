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

/// Builds the parameters for a multi insert query
///
/// e.g:
/// ```
/// use lahak::core::db::build_multi_insert_query_params;
/// let rows = 2;
/// let columns = 3;
/// let multi_params = build_multi_insert_query_params(rows, columns);
/// assert_eq!(multi_params, "($1, $2, $3), ($4, $5, $6)");
///
/// ```
pub fn build_multi_insert_query_params(rows: usize, columns: usize) -> String {
    (0..rows)
        .map(|row_idx| {
            let col_params = (1..=columns)
                .map(|col_idx| format!("${}", row_idx * columns + col_idx))
                .collect::<Vec<String>>()
                .join(", ");
            format!("({col_params})")
        })
        .collect::<Vec<String>>()
        .join(", ")
}
