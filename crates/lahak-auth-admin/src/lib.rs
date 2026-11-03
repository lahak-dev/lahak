pub mod admin;
pub mod forms;
pub mod models;

use axum_login::predicate_required;
use lahak_admin::{AdminApp, AdminSite};
use lahak_core::app::AppRegistration;

pub fn register(settings: &lahak_core::configuration::Settings) -> AppRegistration {
    let site = AdminSite::new()
        .register::<admin::UserAdmin>()
        .register::<admin::GroupAdmin>();
    let admin = AdminApp::new(site);
    AppRegistration::new(
        "auth-admin",
        settings.application.admin_url.clone(),
        admin.routes().layer(predicate_required!(
            lahak_admin::admin::access::can_connect_to_admin,
            lahak_auth::routes::create_redirect_for_login()
        )),
    )
    .with_static_assets::<lahak_admin::StaticAssets>()
    .with_translations(&*lahak_admin::LOCALES)
}
