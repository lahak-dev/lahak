use std::sync::Arc;

use axum::Router;
use axum_login::predicate_required;

use crate::core::admin::module::{AdminMeta, AdminModule};
use crate::core::app::AppRegistration;
use crate::core::state::AppState;

pub mod access;
pub mod errors;
pub mod extractors;
pub mod module;
pub mod routes;
pub mod templates;

pub struct AdminApp {
    routes: Router<AppState>,
}

pub struct AdminSite {
    routes: Router<AppState>,
    metadata: Vec<&'static AdminMeta>,
}

impl AdminSite {
    pub fn new() -> Self {
        Self {
            routes: Router::new().route(
                "/",
                axum::routing::get(crate::core::admin::routes::admin_index),
            ),
            metadata: vec![],
        }
    }

    pub fn register<M: AdminModule>(mut self) -> Self {
        self.routes = self
            .routes
            .nest(&format!("/{}/", M::META.model_name), M::get_routes());
        self.metadata.push(M::META);
        self
    }
}

impl AdminApp {
    pub fn new(site: AdminSite) -> Self {
        let metadata = Arc::new(site.metadata);
        Self {
            routes: site.routes.layer(axum::Extension(metadata)),
        }
    }
}

pub fn register(settings: &crate::core::configuration::Settings) -> AppRegistration {
    let site = AdminSite::new()
        .register::<crate::auth::admin::UserAdmin>()
        .register::<crate::auth::admin::GroupAdmin>();
    let admin = AdminApp::new(site);
    AppRegistration::new(
        settings.application.admin_url.clone(),
        admin.routes.layer(predicate_required!(
            crate::core::admin::access::can_connect_to_admin,
            crate::auth::routes::create_redirect_for_login()
        )),
    )
}
