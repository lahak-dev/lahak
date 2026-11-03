use std::collections::HashSet;

use crate::{
    app::AppRegistration,
    configuration::Settings,
    db::{get_db_conn, ConnOpts::WithDB},
    migrations::{migration_status, run_migrations, MigrationError},
};

/// Apply pending migrations from all registered apps.
pub async fn migrate(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> Result<(), MigrationError> {
    tracing::info!("Applying app migrations ...");
    let pool = get_db_conn(&settings.database, WithDB).await;
    let before = migration_status(&pool, registrations).await?;
    let after = run_migrations(&pool, registrations).await?;

    let applied_before = before
        .iter()
        .filter(|migration| migration.applied)
        .map(|migration| (migration.app_id.as_str(), migration.migration_id.as_str()))
        .collect::<HashSet<_>>();
    let newly_applied = after
        .iter()
        .filter(|migration| {
            migration.applied
                && !applied_before
                    .contains(&(migration.app_id.as_str(), migration.migration_id.as_str()))
        })
        .collect::<Vec<_>>();

    tracing::info!("Applied {} migrations:", newly_applied.len());
    for migration in newly_applied {
        tracing::info!(
            "{}:{} ({})",
            migration.app_id,
            migration.migration_id,
            migration.description
        );
    }
    Ok(())
}

/// Display migration state for all registered apps.
pub async fn show_migrations(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> Result<(), MigrationError> {
    let pool = get_db_conn(&settings.database, WithDB).await;
    let migrations = migration_status(&pool, registrations).await?;

    println!("Migrations:\n");
    for migration in migrations {
        let status = if migration.applied { "V" } else { " " };
        println!(
            "[{status}] {}:{} ({})",
            migration.app_id, migration.migration_id, migration.description
        );
    }
    Ok(())
}
