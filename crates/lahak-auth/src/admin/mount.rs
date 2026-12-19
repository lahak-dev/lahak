//! Mount the reusable admin site on top of this crate's auth integration.

use std::sync::Arc;

use axum::{middleware, Extension, Router};

use lahak_admin::admin::history::AdminHistory;
use lahak_admin::AdminSite;
use lahak_core::{
    admin::AdminAuthorizer, app::AppRegistration, configuration::Settings,
    i18n::AppTranslationContext, state::AppState, urls::UrlRegistry,
};

use super::access::{admin_guard, AuthAdminAuthorizer};
use super::history::DbAdminHistory;
use super::noindex::add_admin_noindex;

/// Build the admin router, gated by the built-in auth integration and mounted
/// at `settings.application.admin_url`.
///
/// The router is returned unattached; the host merges it into its own router so
/// the admin site inherits the host's layer stack (sessions, CSRF, trailing
/// slash, tracing, ...).
pub fn mount_admin(settings: &Settings, registrations: &[AppRegistration]) -> Router<AppState> {
    mount_admin_with(settings, registrations, AuthAdminAuthorizer)
}

/// Like [`mount_admin`], but with a caller-supplied authorizer.
///
/// Use this when the site-wide auth gate should still be [`admin_guard`] but
/// per-model permissions are resolved by a different backend.
pub fn mount_admin_with<A>(
    settings: &Settings,
    registrations: &[AppRegistration],
    authorizer: A,
) -> Router<AppState>
where
    A: AdminAuthorizer,
{
    mount_admin_with_history(settings, registrations, authorizer, DbAdminHistory)
}

/// Like [`mount_admin_with`], but with a caller-supplied history store.
pub fn mount_admin_with_history<A, H>(
    settings: &Settings,
    registrations: &[AppRegistration],
    authorizer: A,
    history: H,
) -> Router<AppState>
where
    A: AdminAuthorizer,
    H: AdminHistory,
{
    let site = AdminSite::from_registrations(registrations);
    let authorizer: Arc<dyn AdminAuthorizer> = Arc::new(authorizer);
    let history: Arc<dyn AdminHistory> = Arc::new(history);

    let mut urls =
        UrlRegistry::from_registrations(registrations).expect("valid app route manifest");
    urls.insert_manifest("i18n", &lahak_core::i18n::route_manifest())
        .expect("valid i18n route manifest");
    urls.insert_manifest_at(
        "admin",
        &settings.application.admin_url,
        &lahak_admin::admin::route_manifest(registrations),
    )
    .expect("valid admin route manifest");
    let urls = Arc::new(urls);

    let routes = site
        .routes()
        .layer(Extension(authorizer))
        .layer(Extension(history))
        .layer(Extension(AppTranslationContext::new(
            "auth-admin".to_owned(),
            Some(&*lahak_admin::LOCALES),
        )))
        .layer(middleware::from_fn_with_state(urls, admin_guard))
        .layer(middleware::from_fn(add_admin_noindex));

    Router::<AppState>::new()
        .nest(&settings.application.admin_url, routes)
        .merge(lahak_admin::static_routes())
}
