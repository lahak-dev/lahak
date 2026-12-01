#[cfg(feature = "admin")]
pub mod admin;
pub mod backend;
mod cli;
pub mod errors;
pub mod forms;
mod i18n;
mod migrations;
pub mod models;
pub mod rate_limit;
pub mod routes;
pub mod session;

use axum::routing::get;
use lahak_core::app::AppRegistration;
use lahak_core::urls::AppRouter;
use routes::{do_login, do_logout, login, logout_confirm};

pub use async_trait::async_trait;
pub use backend::{AuthBackend, AuthConfig, Credentials, DatabaseBackend};
pub use errors::AuthError;
pub use models::{Permission, User};
pub use session::AuthSession;
pub use uuid::Uuid;

pub fn register() -> AppRegistration {
    let (routes, url_routes) = AppRouter::new()
        .route("login", "/login", get(login).post(do_login))
        .route("logout", "/logout", get(logout_confirm).post(do_logout))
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
        .with_static_assets::<lahak_admin::StaticAssets>();

    registration
}
