//! The App trait used for registring the app with the server.
//!
//! That includes:
//! * Getting routes
//! * The permissions the app registers
//! * AdminSites for the app models

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use axum::{routing::get, Router};
use axum_login::predicate_required;
use sqlx::PgPool;

use super::admin::module::AdminModule;
use super::state::AppState;

pub trait App: Send + Sync {
    /// Get the routes for the app
    fn get_routes(&self) -> axum::Router<crate::core::state::AppState>;

    /// Get the optional models names the app, will be used to calculate the default permissions
    fn get_models_names(&self) -> Option<Vec<String>> {
        None
    }

    /// The default permissions to create during registration, based on the models names
    fn get_defult_permissions(&self) -> Option<Vec<String>> {
        self.get_models_names().map(|models_names| {
            models_names
                .iter()
                .flat_map(|model_name| {
                    vec![
                        format!("{model_name}.add"),
                        format!("{model_name}.change"),
                        format!("{model_name}.delete"),
                        format!("{model_name}.view"),
                    ]
                })
                .collect()
        })
    }

    /// Get the permissions the app registers
    fn get_permissions(&self) -> Option<Vec<String>> {
        self.get_defult_permissions()
    }

    /// Get the admin sites for the app models
    fn get_admin_modules(&self) -> Option<Vec<Arc<dyn AdminModule>>> {
        None
    }
}

pub(crate) struct AppEntry {
    pub url_root: String,
    pub app: Box<dyn App>,
}

#[derive(Default, Clone)]
pub struct AppRegistry {
    pub(crate) apps: Arc<Mutex<Vec<AppEntry>>>,
    pub(crate) admin_models: Arc<Mutex<HashMap<String, Arc<dyn AdminModule>>>>,
}

impl AppRegistry {
    pub fn register(&mut self, url_root: String, app: Box<dyn App>) {
        let mut apps = self.apps.lock().unwrap();
        let app_admin_modules = &app.get_admin_modules();
        apps.push(AppEntry { url_root, app });
        let mut admin_models = self.admin_models.lock().unwrap();
        if let Some(admin_modules) = app_admin_modules {
            for admin_model in admin_modules {
                admin_models.insert(
                    admin_model.get_model_name().to_string(),
                    admin_model.clone(),
                );
            }
        }
    }

    /// Get the routes for all the registered apps, excluding the admin routes
    pub fn get_routes(&self) -> Router<AppState> {
        let apps = self.apps.lock().unwrap();
        let mut router = Router::new();
        for app_entry in apps.iter() {
            let app_routes = app_entry.app.get_routes();
            if app_entry.url_root.is_empty() {
                router = router.merge(app_routes);
            } else {
                router = router.nest(&app_entry.url_root, app_routes);
            }
        }
        router
    }

    /// Get the admin routes for all the registered apps
    pub fn get_admin_routes(&self) -> Router<AppState> {
        let apps = self.apps.lock().unwrap();
        let mut router = Router::new().route("/", get(crate::core::admin::routes::admin_index));

        for app_entry in apps.iter() {
            let app_admin_modules = app_entry.app.get_admin_modules();
            if let Some(admin_modules) = app_admin_modules {
                for admin_model in admin_modules.into_iter() {
                    router = router.nest(
                        &format!("/{}/", admin_model.get_model_name()),
                        admin_model.get_routes(),
                    );
                }
            }
        }

        router.layer(predicate_required!(
            crate::core::admin::access::can_connect_to_admin,
            crate::auth::routes::create_redicrect_for_login()
        ))
    }

    pub async fn ensure_permissions(&self, db_pool: PgPool) {
        let apps = self.apps.clone();
        let permissions: Vec<String> = apps
            .lock()
            .unwrap()
            .iter()
            .filter_map(|app_entry| app_entry.app.get_permissions())
            .flatten()
            .collect();
        tracing::info!("Ensuring {} permissions", permissions.len());

        let result = sqlx::query(
            r#"INSERT INTO permissions (name)
                SELECT * from UNNEST ($1::text[])
              ON CONFLICT (name) DO NOTHING"#,
        )
        .bind(&permissions)
        .execute(&db_pool)
        .await;
        if let Ok(res) = result {
            tracing::info!("{} new Permissions inserted", res.rows_affected());
        } else {
            tracing::error!("Failed to insert permissions: {:?}", result);
        }
    }
}
