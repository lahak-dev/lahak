//! Dependency-aware migrations contributed by registered apps.

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{
    migrate::{Migrate, Migration, MigrationType, Migrator},
    postgres::PgPool,
    AssertSqlSafe, SqlSafeStr,
};
use thiserror::Error;

use crate::app::{validate_registrations, AppRegistration};

const MIGRATIONS_TABLE: &str = "_sqlx_migrations";

/// A dependency on one migration from any registered app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MigrationDependency {
    /// App that owns the required migration.
    pub app_id: &'static str,
    /// Migration identifier within the app.
    pub migration_id: &'static str,
}

impl MigrationDependency {
    /// Declare a dependency on another app's migration.
    pub const fn new(app_id: &'static str, migration_id: &'static str) -> Self {
        Self {
            app_id,
            migration_id,
        }
    }
}

/// One SQL schema change owned by an app.
#[derive(Clone, Copy, Debug)]
pub struct AppMigration {
    /// Migration identifier within the app.
    pub id: &'static str,
    /// Human-readable description shown in migration status output.
    pub description: &'static str,
    /// Migrations that must run before this one.
    pub dependencies: &'static [MigrationDependency],
    /// SQL applied when migrating forward.
    pub up_sql: &'static str,
    /// Optional SQL applied when reversing the migration.
    pub down_sql: Option<&'static str>,
}

impl AppMigration {
    /// Define one app-owned migration.
    pub const fn new(
        id: &'static str,
        description: &'static str,
        dependencies: &'static [MigrationDependency],
        up_sql: &'static str,
        down_sql: Option<&'static str>,
    ) -> Self {
        Self {
            id,
            description,
            dependencies,
            up_sql,
            down_sql,
        }
    }
}

/// Migration state shown by `show-migrations` and returned after migration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationStatus {
    /// App that owns the migration.
    pub app_id: String,
    /// Migration identifier within the app.
    pub migration_id: String,
    /// Human-readable migration description.
    pub description: String,
    /// Whether the migration is recorded as applied.
    pub applied: bool,
}

/// Errors returned while validating or running migrations.
#[derive(Debug, Error)]
pub enum MigrationError {
    /// App registrations were invalid.
    #[error("invalid app registrations: {0}")]
    InvalidAppRegistrations(String),
    /// A migration identifier contains unsupported characters.
    #[error("invalid migration ID `{migration_id}` for app `{app_id}`")]
    InvalidMigrationId {
        /// App that owns the migration.
        app_id: String,
        /// Invalid migration identifier.
        migration_id: String,
    },
    /// Two migrations use the same app and identifier.
    #[error("duplicate migration `{app_id}:{migration_id}`")]
    DuplicateMigration {
        /// App that owns the migration.
        app_id: String,
        /// Duplicate migration identifier.
        migration_id: String,
    },
    /// A dependency does not name a registered migration.
    #[error("migration `{migration}` depends on missing migration `{dependency}`")]
    MissingDependency {
        /// Migration containing the dependency.
        migration: String,
        /// Missing dependency.
        dependency: String,
    },
    /// Dependencies form a cycle.
    #[error("migration dependency cycle: {0}")]
    DependencyCycle(String),
    /// A migration has no forward SQL.
    #[error("migration SQL is empty for `{app_id}:{migration_id}`")]
    EmptyMigration {
        /// App that owns the migration.
        app_id: String,
        /// Migration with empty SQL.
        migration_id: String,
    },
    /// Two migrations map to the same stable SQLx version.
    #[error("stable SQLx migration version collision between `{first}` and `{second}`")]
    VersionCollision {
        /// First conflicting migration.
        first: String,
        /// Second conflicting migration.
        second: String,
    },
    /// The database has an applied migration this build does not register.
    #[error(
        "database contains an applied migration not registered by this build (SQLx version {0})"
    )]
    UnknownAppliedVersion(i64),
    /// An applied migration's checksum no longer matches.
    #[error("checksum mismatch for applied migration `{app_id}:{migration_id}`")]
    ChecksumMismatch {
        /// App that owns the migration.
        app_id: String,
        /// Migration with the mismatched checksum.
        migration_id: String,
    },
    /// SQLx's migrator returned an error.
    #[error(transparent)]
    Migrator(#[from] sqlx::migrate::MigrateError),
    /// The database returned an error.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct MigrationKey {
    app_id: String,
    migration_id: String,
}

impl MigrationKey {
    fn new(app_id: &str, migration_id: &str) -> Self {
        Self {
            app_id: app_id.to_owned(),
            migration_id: migration_id.to_owned(),
        }
    }

    fn display(&self) -> String {
        format!("{}:{}", self.app_id, self.migration_id)
    }
}

#[derive(Clone)]
struct PlannedMigration {
    key: MigrationKey,
    description: String,
    dependencies: Vec<MigrationKey>,
    up_sql: &'static str,
    down_sql: Option<&'static str>,
    version: i64,
    checksum: Vec<u8>,
}

/// Validate the migration graph and return its deterministic dependency order.
fn plan_migrations(
    registrations: &[AppRegistration],
) -> Result<Vec<PlannedMigration>, MigrationError> {
    validate_registrations(registrations)
        .map_err(|error| MigrationError::InvalidAppRegistrations(error.to_string()))?;

    let mut migrations = Vec::new();
    let mut indices = BTreeMap::<MigrationKey, usize>::new();

    for app in registrations {
        for migration in app.migrations.into_iter().flatten() {
            if migration.id.trim().is_empty()
                || !migration
                    .id
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
            {
                return Err(MigrationError::InvalidMigrationId {
                    app_id: app.id().to_owned(),
                    migration_id: migration.id.to_owned(),
                });
            }
            if migration.up_sql.trim().is_empty() {
                return Err(MigrationError::EmptyMigration {
                    app_id: app.id().to_owned(),
                    migration_id: migration.id.to_owned(),
                });
            }

            let key = MigrationKey::new(app.id(), migration.id);
            if indices.contains_key(&key) {
                return Err(MigrationError::DuplicateMigration {
                    app_id: key.app_id,
                    migration_id: key.migration_id,
                });
            }

            let dependencies = migration
                .dependencies
                .iter()
                .map(|dependency| MigrationKey::new(dependency.app_id, dependency.migration_id))
                .collect();
            let planned = PlannedMigration {
                key: key.clone(),
                description: migration.description.to_owned(),
                dependencies,
                up_sql: migration.up_sql,
                down_sql: migration.down_sql,
                version: 0,
                checksum: Vec::new(),
            };
            indices.insert(key, migrations.len());
            migrations.push(planned);
        }
    }

    let mut dependency_counts = vec![0usize; migrations.len()];
    let mut dependents = vec![Vec::<usize>::new(); migrations.len()];
    for (dependent_index, migration) in migrations.iter().enumerate() {
        for dependency in &migration.dependencies {
            let Some(&dependency_index) = indices.get(dependency) else {
                return Err(MigrationError::MissingDependency {
                    migration: migration.key.display(),
                    dependency: dependency.display(),
                });
            };
            dependency_counts[dependent_index] += 1;
            dependents[dependency_index].push(dependent_index);
        }
    }

    let mut ready = BTreeSet::new();
    for (index, count) in dependency_counts.iter().enumerate() {
        if *count == 0 {
            ready.insert(migrations[index].key.clone());
        }
    }

    let mut ordered = Vec::with_capacity(migrations.len());
    while let Some(key) = ready.pop_first() {
        let index = indices[&key];
        ordered.push(migrations[index].clone());
        for dependent_index in &dependents[index] {
            dependency_counts[*dependent_index] -= 1;
            if dependency_counts[*dependent_index] == 0 {
                ready.insert(migrations[*dependent_index].key.clone());
            }
        }
    }

    if ordered.len() != migrations.len() {
        let cycle = migrations
            .iter()
            .enumerate()
            .filter(|(index, _)| dependency_counts[*index] > 0)
            .map(|(_, migration)| migration.key.display())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(MigrationError::DependencyCycle(cycle));
    }

    Ok(ordered)
}

/// Apply all pending migrations in dependency order using SQLx's transactional
/// PostgreSQL migrator. The composite app/migration identity is mapped to a
/// stable SQLx version, with collisions validated before connecting.
pub async fn run_migrations(
    pool: &PgPool,
    registrations: &[AppRegistration],
) -> Result<Vec<MigrationStatus>, MigrationError> {
    let (migrator, plan) = build_sqlx_migrator(registrations)?;
    migrator.run(pool).await?;
    migration_status_for_plan(pool, &plan).await
}

/// Validate the registered migration graph without touching a database.
pub fn validate_migrations(registrations: &[AppRegistration]) -> Result<(), MigrationError> {
    build_sqlx_migrator(registrations).map(|_| ())
}

/// Return registered migrations and whether each is applied.
pub async fn migration_status(
    pool: &PgPool,
    registrations: &[AppRegistration],
) -> Result<Vec<MigrationStatus>, MigrationError> {
    let (_, plan) = build_sqlx_migrator(registrations)?;
    migration_status_for_plan(pool, &plan).await
}

fn build_sqlx_migrator(
    registrations: &[AppRegistration],
) -> Result<(Migrator, Vec<PlannedMigration>), MigrationError> {
    let mut plan = plan_migrations(registrations)?;
    let mut versions = HashMap::<i64, MigrationKey>::new();
    let mut sqlx_migrations = Vec::new();

    for migration in &mut plan {
        migration.version = version_for_key(&migration.key);
        if let Some(previous) = versions.insert(migration.version, migration.key.clone()) {
            return Err(MigrationError::VersionCollision {
                first: previous.display(),
                second: migration.key.display(),
            });
        }

        let description = format!("{} ({})", migration.key.display(), migration.description);
        let metadata_comment = migration_metadata_comment(migration);
        let up_sql = format!("{metadata_comment}\n{}", migration.up_sql);
        let migration_type = if migration.down_sql.is_some() {
            MigrationType::ReversibleUp
        } else {
            MigrationType::Simple
        };
        let up = Migration::new(
            migration.version,
            Cow::Owned(description.clone()),
            migration_type,
            AssertSqlSafe(up_sql).into_sql_str(),
            false,
        );
        migration.checksum = up.checksum.to_vec();
        sqlx_migrations.push(up);

        if let Some(down_sql) = migration.down_sql {
            sqlx_migrations.push(Migration::new(
                migration.version,
                Cow::Owned(description),
                MigrationType::ReversibleDown,
                AssertSqlSafe(format!("{metadata_comment}\n{down_sql}")).into_sql_str(),
                false,
            ));
        }
    }

    let migrator = Migrator {
        migrations: Cow::Owned(sqlx_migrations),
        ..Migrator::DEFAULT
    };
    Ok((migrator, plan))
}

fn version_for_key(key: &MigrationKey) -> i64 {
    let digest = Sha256::digest(format!("{}:{}", key.app_id, key.migration_id).as_bytes());
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(&digest[..8]);
    let version = (u64::from_be_bytes(bytes) & i64::MAX as u64) as i64;
    version.max(1)
}

fn migration_metadata_comment(migration: &PlannedMigration) -> String {
    let dependencies = migration
        .dependencies
        .iter()
        .map(MigrationKey::display)
        .collect::<Vec<_>>()
        .join(",");
    let down_checksum = migration
        .down_sql
        .map(|sql| format!("{:x}", Sha256::digest(sql.as_bytes())))
        .unwrap_or_else(|| "none".to_owned());

    format!(
        "-- lahak-app: {}\n-- lahak-migration: {}\n-- lahak-dependencies: {}\n-- lahak-down-checksum: {}",
        migration.key.app_id, migration.key.migration_id, dependencies, down_checksum
    )
}

async fn migration_status_for_plan(
    pool: &PgPool,
    plan: &[PlannedMigration],
) -> Result<Vec<MigrationStatus>, MigrationError> {
    let mut connection = pool.acquire().await?;
    connection.ensure_migrations_table(MIGRATIONS_TABLE).await?;
    if let Some(version) = connection.dirty_version(MIGRATIONS_TABLE).await? {
        return Err(MigrationError::Migrator(
            sqlx::migrate::MigrateError::Dirty(version),
        ));
    }
    let applied = connection.list_applied_migrations(MIGRATIONS_TABLE).await?;
    let known_versions = plan
        .iter()
        .map(|migration| migration.version)
        .collect::<HashSet<_>>();
    let mut applied_versions = HashSet::new();

    for applied_migration in applied {
        if !known_versions.contains(&applied_migration.version) {
            return Err(MigrationError::UnknownAppliedVersion(
                applied_migration.version,
            ));
        }
        let migration = plan
            .iter()
            .find(|migration| migration.version == applied_migration.version)
            .expect("version was checked against the migration plan");
        if migration.checksum.as_slice() != applied_migration.checksum.as_ref() {
            return Err(MigrationError::ChecksumMismatch {
                app_id: migration.key.app_id.clone(),
                migration_id: migration.key.migration_id.clone(),
            });
        }
        applied_versions.insert(applied_migration.version);
    }

    Ok(plan
        .iter()
        .map(|migration| MigrationStatus {
            app_id: migration.key.app_id.clone(),
            migration_id: migration.key.migration_id.clone(),
            description: migration.description.clone(),
            applied: applied_versions.contains(&migration.version),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use sqlx::postgres::PgPoolOptions;

    use crate::{app::AppRegistration, state::AppState};

    use super::{
        plan_migrations, run_migrations, version_for_key, AppMigration, MigrationDependency,
        MigrationError, MigrationKey,
    };

    static AUTH_MIGRATIONS: &[AppMigration] = &[AppMigration::new(
        "users",
        "create users",
        &[],
        "CREATE TABLE users (id INT)",
        Some("DROP TABLE users"),
    )];
    static BLOG_MIGRATIONS: &[AppMigration] = &[AppMigration::new(
        "posts",
        "create posts",
        &[MigrationDependency::new("auth", "users")],
        "CREATE TABLE posts (id INT)",
        Some("DROP TABLE posts"),
    )];

    fn app(id: &str, migrations: &'static [AppMigration]) -> AppRegistration {
        AppRegistration::new(id, "", Router::<AppState>::new()).with_migrations(migrations)
    }

    #[test]
    fn migration_graph_orders_cross_app_dependencies_and_allows_local_id_collisions() {
        static OTHER_MIGRATIONS: &[AppMigration] = &[AppMigration::new(
            "users",
            "create unrelated table",
            &[],
            "CREATE TABLE other_users (id INT)",
            None,
        )];

        let plan = plan_migrations(&[
            app("blog", BLOG_MIGRATIONS),
            app("auth", AUTH_MIGRATIONS),
            app("other", OTHER_MIGRATIONS),
        ])
        .unwrap();

        let ids = plan
            .iter()
            .map(|migration| migration.key.display())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["auth:users", "blog:posts", "other:users"]);
    }

    #[test]
    fn migration_graph_rejects_missing_dependencies_and_cycles() {
        static MISSING_DEPENDENCY: &[AppMigration] = &[AppMigration::new(
            "posts",
            "create posts",
            &[MigrationDependency::new("auth", "missing")],
            "CREATE TABLE posts (id INT)",
            None,
        )];
        static CYCLE_MIGRATIONS: &[AppMigration] = &[
            AppMigration::new(
                "a",
                "migration a",
                &[MigrationDependency::new("cycle", "b")],
                "SELECT 1",
                None,
            ),
            AppMigration::new(
                "b",
                "migration b",
                &[MigrationDependency::new("cycle", "a")],
                "SELECT 1",
                None,
            ),
        ];

        assert!(matches!(
            plan_migrations(&[app("blog", MISSING_DEPENDENCY)]),
            Err(MigrationError::MissingDependency { .. })
        ));
        assert!(matches!(
            plan_migrations(&[app("cycle", CYCLE_MIGRATIONS)]),
            Err(MigrationError::DependencyCycle(_))
        ));
    }

    #[test]
    fn migration_versions_are_stable_and_namespaced_by_app() {
        let auth = MigrationKey::new("auth", "0001_initial");
        let blog = MigrationKey::new("blog", "0001_initial");

        assert_eq!(version_for_key(&auth), version_for_key(&auth));
        assert_ne!(version_for_key(&auth), version_for_key(&blog));
        assert!(version_for_key(&auth) > 0);
    }

    #[tokio::test]
    async fn migration_runner_future_is_send() {
        fn assert_send<T: Send>(_: T) {}

        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://postgres@localhost/postgres")
            .unwrap();
        assert_send(run_migrations(&pool, &[]));
    }
}
