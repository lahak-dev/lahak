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
    AppMigration::new(
        "0005_user_django_fields",
        "Add first name, last name, and last login to users",
        &[MigrationDependency::new(
            "auth",
            "0004_cascade_group_relationships",
        )],
        include_str!("../migrations/0005_user_django_fields.up.sql"),
        Some(include_str!(
            "../migrations/0005_user_django_fields.down.sql"
        )),
    ),
    AppMigration::new(
        "0006_drop_full_name",
        "Drop the legacy full name column",
        &[MigrationDependency::new("auth", "0005_user_django_fields")],
        include_str!("../migrations/0006_drop_full_name.up.sql"),
        Some(include_str!("../migrations/0006_drop_full_name.down.sql")),
    ),
    AppMigration::new(
        "0007_create_admin_log",
        "Create the admin operation log",
        &[MigrationDependency::new("auth", "0006_drop_full_name")],
        include_str!("../migrations/0007_create_admin_log.up.sql"),
        Some(include_str!("../migrations/0007_create_admin_log.down.sql")),
    ),
    AppMigration::new(
        "0008_create_password_reset_tokens",
        "Create password reset tokens",
        &[MigrationDependency::new("auth", "0007_create_admin_log")],
        include_str!("../migrations/0008_create_password_reset_tokens.up.sql"),
        Some(include_str!(
            "../migrations/0008_create_password_reset_tokens.down.sql"
        )),
    ),
];
