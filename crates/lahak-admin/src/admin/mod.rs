use axum::Router;
use lahak_core::{
    admin::{AdminMeta, AdminModule},
    app::AppRegistration,
    state::AppState,
};

pub mod adapter;
pub mod errors;
pub mod extractors;
pub mod history;
pub mod list;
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
    /// Build a site from every admin module contributed by the given
    /// registrations.
    pub fn from_registrations(registrations: &[AppRegistration]) -> Self {
        registrations
            .iter()
            .flat_map(|registration| registration.admin_modules())
            .fold(Self::default(), |site, module| {
                site.register(module.as_ref())
            })
    }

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
