use crate::common::TestContext;
use lahak_demo::core::migrations::migration_status;
use lahak_demo::register_apps;
use test_context::test_context;

#[test_context(TestContext)]
#[tokio::test]
async fn fresh_database_migrations_are_applied_and_app_scoped(ctx: &mut TestContext) {
    let registrations = register_apps(&ctx.settings);
    let migrations = migration_status(&ctx.db_pool, &registrations)
        .await
        .unwrap();

    assert_eq!(migrations.len(), 8);
    assert!(migrations.iter().all(|migration| migration.applied));
    assert!(migrations
        .iter()
        .all(|migration| migration.app_id == "auth"));
    assert!(migrations
        .iter()
        .any(|migration| migration.migration_id == "0001_create_users_table"));
    assert!(migrations
        .iter()
        .any(|migration| migration.migration_id == "0007_create_admin_log"));
    assert!(migrations
        .iter()
        .any(|migration| migration.migration_id == "0008_create_password_reset_tokens"));
}
