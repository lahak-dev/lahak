use std::ops::DerefMut;

use crate::core::configuration::Settings;
use crate::core::db::{get_db_conn, ConnOpts::WithDB};

mod embedded {
    use refinery::embed_migrations;
    embed_migrations!();
}

/// Runs the migrations
pub async fn migrate(settings: &Settings) {
    tracing::info!("Applying migrations ...");
    let db_pool = get_db_conn(&settings.database, WithDB).await;
    let mut conn = db_pool.get().await.unwrap();
    let client = conn.deref_mut().deref_mut();
    let report = embedded::migrations::runner()
        .run_async(client)
        .await
        .unwrap();

    let migrations = report.applied_migrations();
    tracing::info!("Applied {} migrations", migrations.len());
    for migration in migrations {
        tracing::info!("\t{}", migration);
    }
}
