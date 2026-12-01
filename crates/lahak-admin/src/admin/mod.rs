use axum::Router;
use lahak_core::{
    admin::{AdminMeta, AdminModule},
    app::AppRegistration,
    state::AppState,
};

/// CRUD adapters from module metadata to admin pages.
pub mod adapter;
/// Admin error types.
pub mod errors;
/// Admin request extractors.
pub mod extractors;
/// Admin operation history.
pub mod history;
/// Admin list state, pagination, filters, and rendering.
pub mod list;
/// The admin module contract.
pub mod module;
/// Admin HTTP routes.
pub mod routes;
/// Admin page templates and rendering contexts.
pub mod templates;

use lahak_core::urls::{RouteManifest, UrlArgs};

/// Reverse a framework-owned admin route.
///
/// Admin names are generated from the same module metadata that mounts the
/// routes, so a missing name is an internal configuration bug.
pub fn reverse_url(state: &AppState, name: &str, args: UrlArgs) -> String {
    state
        .urls
        .reverse(name, args)
        .unwrap_or_else(|error| panic!("admin route `{name}` must be registered: {error}"))
        .into_string()
}

/// Route-name helpers for the standard admin CRUD pages.
pub mod route_names {
    use lahak_core::admin::{admin_route_name, ADMIN_INDEX_ROUTE};

    /// The admin dashboard.
    pub const fn index() -> &'static str {
        ADMIN_INDEX_ROUTE
    }

    /// The list page for a model.
    pub fn changelist(model: &str) -> String {
        admin_route_name(model, "changelist")
    }

    /// The add page for a model.
    pub fn add(model: &str) -> String {
        admin_route_name(model, "add")
    }

    /// The edit page for a model item.
    pub fn change(model: &str) -> String {
        admin_route_name(model, "change")
    }

    /// The delete confirmation page for a model item.
    pub fn delete(model: &str) -> String {
        admin_route_name(model, "delete")
    }

    /// The operation history for a model item.
    pub fn history(model: &str) -> String {
        admin_route_name(model, "history")
    }
}

/// Build the admin site's route manifest.
///
/// Paths are relative to the configured admin URL. The host registers them
/// under the `admin:` namespace.
pub fn route_manifest(registrations: &[AppRegistration]) -> RouteManifest {
    let mut manifest = RouteManifest::new().route("index", "");
    for app in registrations {
        for module in app.admin_modules() {
            let model = module.metadata().model_name;
            manifest = manifest
                .route(format!("{model}_changelist"), format!("/{model}/"))
                .route(format!("{model}_add"), format!("/{model}/new"))
                .route(format!("{model}_change"), format!("/{model}/{{item_id}}"))
                .route(
                    format!("{model}_delete"),
                    format!("/{model}/{{item_id}}/delete"),
                )
                .route(
                    format!("{model}_history"),
                    format!("/{model}/{{item_id}}/history"),
                );
            for route in module.named_routes() {
                manifest = manifest.route(
                    format!("{model}_{}", route.name()),
                    format!("/{model}{}", route.path()),
                );
            }
        }
    }
    manifest
}

/// Human-readable names for the standard actions, used by checks and docs.
pub const STANDARD_ROUTE_ACTIONS: &[&str] = &["changelist", "add", "change", "delete", "history"];

/// A mounted admin site containing route metadata for registered modules.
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

    /// Mount an admin module's routes and metadata.
    pub fn register(mut self, module: &dyn AdminModule) -> Self {
        self.routes = self.routes.nest(
            &format!("/{}/", module.metadata().model_name),
            module.routes(),
        );
        self.metadata.push(module.metadata());
        self
    }

    /// Build the admin router with module metadata available to handlers.
    pub fn routes(&self) -> Router<AppState> {
        self.routes
            .clone()
            .layer(axum::Extension(std::sync::Arc::new(self.metadata.clone())))
    }
}
