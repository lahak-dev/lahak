#[cfg(feature = "admin")]
pub mod admin;
pub mod backend;
mod cli;
pub mod errors;
pub mod forms;
mod i18n;
mod migrations;
pub mod models;
pub mod routes;

use axum::{extract::Request, middleware::Next, response::Response, routing::get, Router};
use lahak_core::app::AppRegistration;
use routes::{do_login, login, logout};

/// Makes the authentication state available to core's presentation
/// extractors without making the core crate depend on this auth crate.
pub async fn template_user(mut request: Request, next: Next) -> Response {
    let user = request
        .extensions()
        .get::<backend::AuthSession>()
        .and_then(|session| session.user.as_ref())
        .map(|user| lahak_core::extractors::TemplateUser {
            username: user.username.clone(),
            email: user.email.clone(),
        });
    request.extensions_mut().insert(user);
    next.run(request).await
}

pub fn register() -> AppRegistration {
    let registration = AppRegistration::new(
        "auth",
        "/auth",
        Router::new()
            .route("/login", get(login).post(do_login))
            .route("/logout", get(logout)),
    )
    .with_model_permissions(["user", "group"])
    .with_cli(cli::get_auth_commands(), cli::AuthCliHandler)
    .with_translations(&*i18n::LOCALES)
    .with_migrations(migrations::AUTH_MIGRATIONS);

    #[cfg(feature = "admin")]
    let registration = registration
        .with_admin_module(admin::modules::UserAdmin {})
        .with_admin_module(admin::modules::GroupAdmin {})
        .with_static_assets::<lahak_admin::StaticAssets>();

    registration
}
