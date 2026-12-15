#![warn(missing_docs)]

//! Authentication, users, permissions, sessions, and password reset for Lahak.
//!
//! The crate ships a built-in users and groups schema, database-backed
//! authentication, login rate limiting, and routes for login, logout, and
//! password reset. Enable the `admin` feature to register the built-in user and
//! group admin modules.

/// Built-in user and group administration modules.
#[cfg(feature = "admin")]
pub mod admin;
/// Authentication backends and credentials.
pub mod backend;
mod cli;
/// Authentication and user-management error types.
pub mod errors;
/// Login, registration, and password reset forms.
pub mod forms;
mod i18n;
mod migrations;
/// User, permission, and group models.
pub mod models;
/// Single-use password reset tokens.
pub mod password_reset;
/// Per-user and global login rate limiting.
pub mod rate_limit;
/// Login, logout, and password reset HTTP routes.
pub mod routes;
/// Session-backed authentication state.
pub mod session;

use axum::routing::get;
use lahak_core::app::AppRegistration;
use lahak_core::urls::AppRouter;
use routes::{
    do_login, do_logout, do_password_reset, do_password_reset_confirm, login, logout_confirm,
    password_reset, password_reset_confirm,
};

pub use async_trait::async_trait;
pub use backend::{AuthBackend, AuthConfig, Credentials, DatabaseBackend};
pub use errors::AuthError;
pub use models::{Permission, User};
pub use password_reset::PasswordResetToken;
pub use session::AuthSession;
pub use uuid::Uuid;

/// Register the authentication app with its routes, CLI commands, migrations,
/// translations, and optional admin modules.
pub fn register() -> AppRegistration {
    let (routes, url_routes) = AppRouter::new()
        .route("login", "/login", get(login).post(do_login))
        .route("logout", "/logout", get(logout_confirm).post(do_logout))
        .route(
            "password_reset",
            "/password-reset",
            get(password_reset).post(do_password_reset),
        )
        .route(
            "password_reset_confirm",
            "/password-reset/confirm",
            get(password_reset_confirm).post(do_password_reset_confirm),
        )
        .into_parts();

    let registration = AppRegistration::new("auth", "/auth", routes)
        .with_url_routes(url_routes)
        .with_model_permissions(["user", "group"])
        .with_cli(cli::get_auth_commands(), cli::AuthCliHandler)
        .with_translations(&*i18n::LOCALES)
        .with_migrations(migrations::AUTH_MIGRATIONS);

    #[cfg(feature = "admin")]
    let registration = registration
        .with_admin_module(lahak_admin::crud::<admin::modules::UserAdmin>())
        .with_admin_module(lahak_admin::crud::<admin::modules::GroupAdmin>())
        .with_static_assets_at::<lahak_admin::StaticAssets>("admin");

    registration
}
