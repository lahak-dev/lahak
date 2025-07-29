use std::cmp::Reverse;

use crate::core::configuration::Settings;
use crate::core::db::{get_db_conn, ConnOpts::WithDB, MIGRATOR};
use sqlx::migrate::{Migrate, Migration, MigrationType};

/// Runs the migrations
pub async fn migrate(settings: &Settings) {
    tracing::info!("Applying migrations ...");
    let pool = get_db_conn(&settings.database, WithDB).await;
    let mut conn = pool.acquire().await.unwrap().detach();
    // Get applied migrations before running
    let before = conn.list_applied_migrations().await.unwrap_or_default();
    let before_versions: Vec<_> = before.iter().map(|m| m.version).collect();

    // Run migrations
    if let Err(e) = MIGRATOR.run(&pool).await {
        tracing::error!("Migration failed: {}", e);
        return;
    }

    // Get applied migrations after running
    let after = match conn.list_applied_migrations().await {
        Ok(m) => m,
        Err(e) => {
            tracing::error!("Failed to get applied migrations after running: {}", e);
            return;
        }
    };

    // Find migrations that were newly applied
    let newly_applied: Vec<_> = after
        .iter()
        .filter(|m| !before_versions.contains(&m.version))
        .collect();

    tracing::info!("Applied {} migrations:", newly_applied.len());
    for m in newly_applied {
        tracing::info!("{}", m.version);
    }
}

/// Show the migrations
pub async fn show_migrations(settings: &Settings) {
    let pool = get_db_conn(&settings.database, WithDB).await;
    let mut conn = pool.acquire().await.unwrap().detach();

    // Get applied migrations before running
    let already_applied = conn.list_applied_migrations().await.unwrap_or_default();
    let mut all_migrations = MIGRATOR
        .iter()
        .filter(|m| m.migration_type == MigrationType::ReversibleUp)
        .collect::<Vec<_>>();
    all_migrations.sort_by_key(|m| Reverse(m.version));
    let (pending, applied): (Vec<&Migration>, Vec<&Migration>) = all_migrations
        .into_iter()
        .partition(|m| !already_applied.iter().any(|am| am.version == m.version));
    println!("Migrations:\n");
    for migration in pending {
        println!("[ ] {} ({})", migration.description, migration.version);
    }
    for migration in applied {
        println!("[V] {} ({})", migration.description, migration.version);
    }
}
