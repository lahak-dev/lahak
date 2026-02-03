use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use axum::routing::get;
use axum::Router;
use axum_login::predicate_required;

use crate::core::admin::module::AdminModule;
use crate::core::app::App;
use crate::core::state::AppState;

pub mod access;
pub mod errors;
pub mod extractors;

pub mod module;
pub mod routes;
pub mod templates;

#[derive(Default)]
pub struct AdminApp {
    pub admin_modules: Arc<RwLock<HashMap<String, Arc<dyn AdminModule>>>>,
}

impl AdminApp {
    pub fn new(admin_modules: Arc<RwLock<HashMap<String, Arc<dyn AdminModule>>>>) -> Self {
        Self { admin_modules }
    }
}

impl App for AdminApp {
    fn get_routes(&self) -> axum::Router<AppState> {
        let admin_models = self.admin_modules.read().unwrap();
        let mut router = Router::new().route("/", get(crate::core::admin::routes::admin_index));

        for (_model_name, admin_model) in admin_models.iter() {
            router = router.nest(
                &format!("/{}/", admin_model.meta().model_name),
                admin_model.get_routes(),
            );
        }

        router.layer(predicate_required!(
            crate::core::admin::access::can_connect_to_admin,
            crate::auth::routes::create_redirect_for_login()
        ))
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}
