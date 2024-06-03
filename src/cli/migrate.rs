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

/// Show the migrations
pub async fn show_migrations(settings: &Settings) {
    let db_pool = get_db_conn(&settings.database, WithDB).await;
    let mut conn = db_pool.get().await.unwrap();
    let client = conn.deref_mut().deref_mut();
    let runner = embedded::migrations::runner();

    let mut applied_migrations = {
        let m = runner.get_applied_migrations_async(client).await;
        match m {
            Ok(applied) => applied,
            Err(_) => Vec::new(),
        }
    };
    applied_migrations.reverse();
    let mut all_migrations = runner.get_migrations().to_owned();
    all_migrations.sort_by_key(|m| m.version());
    let mut pending_migrations = all_migrations
        .iter()
        .skip(applied_migrations.len())
        .collect::<Vec<_>>();
    pending_migrations.reverse();

    println!("Migrations:\n");
    for migration in pending_migrations {
        println!("[ ] {migration}");
    }
    for migration in applied_migrations {
        println!("[V] {migration}");
    }
}
