use axum::Router;
use lahak_core::{
    admin::{AdminMeta, AdminModule},
    state::AppState,
};

pub mod errors;
pub mod extractors;
pub mod module;
pub mod routes;
pub mod templates;

pub struct AdminSite {
    routes: Router<AppState>,
    metadata: Vec<&'static AdminMeta>,
}

impl Default for AdminSite {
    fn default() -> Self {
        Self {
            routes: Router::new().route("/", axum::routing::get(crate::admin::routes::admin_index)),
            metadata: vec![],
        }
    }
}

impl AdminSite {
    pub fn register(mut self, module: &dyn AdminModule) -> Self {
        self.routes = self.routes.nest(
            &format!("/{}/", module.metadata().model_name),
            module.routes(),
        );
        self.metadata.push(module.metadata());
        self
    }

    pub fn routes(&self) -> Router<AppState> {
        self.routes
            .clone()
            .layer(axum::Extension(std::sync::Arc::new(self.metadata.clone())))
    }
}
