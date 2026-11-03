use lahak_core::migrations::{AppMigration, MigrationDependency};

pub const AUTH_MIGRATIONS: &[AppMigration] = &[
    AppMigration::new(
        "0001_create_users_table",
        "Create users table",
        &[],
        include_str!("../migrations/0001_create_users_table.up.sql"),
        Some(include_str!(
            "../migrations/0001_create_users_table.down.sql"
        )),
    ),
    AppMigration::new(
        "0002_create_groups_permissions",
        "Create groups and permissions tables",
        &[MigrationDependency::new("auth", "0001_create_users_table")],
        include_str!("../migrations/0002_create_groups_permissions.up.sql"),
        Some(include_str!(
            "../migrations/0002_create_groups_permissions.down.sql"
        )),
    ),
    AppMigration::new(
        "0003_cascade_user_relationships",
        "Cascade user relationship deletes",
        &[MigrationDependency::new(
            "auth",
            "0002_create_groups_permissions",
        )],
        include_str!("../migrations/0003_cascade_user_relationships.up.sql"),
        Some(include_str!(
            "../migrations/0003_cascade_user_relationships.down.sql"
        )),
    ),
    AppMigration::new(
        "0004_cascade_group_relationships",
        "Cascade group relationship deletes",
        &[MigrationDependency::new(
            "auth",
            "0003_cascade_user_relationships",
        )],
        include_str!("../migrations/0004_cascade_group_relationships.up.sql"),
        Some(include_str!(
            "../migrations/0004_cascade_group_relationships.down.sql"
        )),
    ),
];
