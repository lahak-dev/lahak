//! The App trait used for registring the app with the server.
//!
//! That includes:
//! * Getting routes
//! * The permissions the app registers
//! * AdminSites for the app models

use std::sync::{Arc, Mutex};

use axum::Router;

use super::{admin::AdminModel, state::AppState};

pub trait App: Send + Sync {
    /// Get the routes for the app
    fn get_routes(&self) -> axum::Router<crate::core::state::AppState>;

    /// Get the permissions the app registers
    fn get_permissions(&self) -> Vec<String> {
        vec![]
    }
    /// Get the admin sites for the app models
    fn get_admin_sites(&self) -> Vec<Box<dyn AdminModel>> {
        vec![]
    }
}

struct AppEntry {
    pub url_root: String,
    pub app: Box<dyn App>,
}

#[derive(Default)]
pub struct AppRegistry {
    apps: Arc<Mutex<Vec<AppEntry>>>,
}

impl AppRegistry {
    pub fn register(&mut self, url_root: String, app: Box<dyn App>) {
        let mut apps = self.apps.lock().unwrap();
        apps.push(AppEntry { url_root, app });
    }

    pub fn get_routes(&self) -> Router<AppState> {
        let apps = self.apps.lock().unwrap();
        let mut router = Router::new();
        for app_entry in apps.iter() {
            let app = app_entry.app.get_routes();
            router = router.nest(&app_entry.url_root, app);
        }
        router
    }
}
