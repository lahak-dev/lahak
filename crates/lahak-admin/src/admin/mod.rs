use std::sync::Arc;

use crate::admin::module::{AdminMeta, AdminModule};
use axum::Router;
use lahak_core::state::AppState;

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
            routes: Router::new().route("/", axum::routing::get(crate::admin::routes::admin_index)),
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

    pub fn routes(&self) -> Router<AppState> {
        self.routes.clone()
    }
}
