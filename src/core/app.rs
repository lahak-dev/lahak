//! The App trait used for registring the app with the server.
//!
//! That includes:
//! * Getting routes
//! * The permissions the app registers
//! * AdminSites for the app models
//! * CLI commands

use std::{
    any::Any,
    collections::HashMap,
    sync::{Arc, RwLock},
};

use axum::Router;
use clap::Command;
use sqlx::PgPool;

use super::admin::module::AdminModule;
use super::configuration::settings::Settings;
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

    fn as_any(&self) -> Option<&dyn Any> {
        None
    }

    /// Get CLI commands provided by this app
    fn get_cli_commands(&self) -> Vec<Command> {
        vec![]
    }

    /// Get a CLI command handler for this app
    fn get_cli_handler(&self) -> Option<Box<dyn CliCommandHandler>> {
        None
    }
}

pub struct AppEntry {
    pub url_root: String,
    pub app: Box<dyn App>,
    pub cli_handler: Option<Arc<dyn CliCommandHandler>>,
}

#[derive(Default, Clone)]
pub struct AppRegistry {
    pub(crate) apps: Arc<RwLock<Vec<AppEntry>>>,
    pub(crate) admin_modules: Arc<RwLock<HashMap<String, Arc<dyn AdminModule>>>>,
}

/// Trait for handling CLI commands from an app
#[async_trait::async_trait]
pub trait CliCommandHandler: Send + Sync {
    /// Handle a CLI command
    async fn handle_command(
        &self,
        command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
    );
}

impl AppRegistry {
    pub fn register(&mut self, url_root: String, app: Box<dyn App>) {
        let mut apps = self.apps.write().unwrap();
        let app_admin_modules = &app.get_admin_modules();
        let cli_handler = app.get_cli_handler().map(Arc::from);
        apps.push(AppEntry {
            url_root,
            app,
            cli_handler,
        });
        let mut admin_models = self.admin_modules.write().unwrap();
        if let Some(admin_modules) = app_admin_modules {
            for admin_model in admin_modules {
                admin_models.insert(
                    admin_model.meta().model_name.to_string(),
                    admin_model.clone(),
                );
            }
        }
    }

    /// Get the routes for all the registered apps, excluding the admin routes
    pub fn get_routes(&self) -> Router<AppState> {
        let apps = self.apps.read().unwrap();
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
    // Removed get_admin_routes. Admin routes are now handled by AdminApp::get_routes.
    pub async fn ensure_permissions(&self, db_pool: PgPool) {
        let apps = self.apps.clone();
        let permissions: Vec<String> = apps
            .read()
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

    /// Collect all CLI commands from registered apps
    pub fn get_cli_commands(&self) -> Vec<Command> {
        let apps = self.apps.read().unwrap();
        apps.iter()
            .flat_map(|app_entry| app_entry.app.get_cli_commands())
            .collect()
    }

    /// Handle a CLI command by finding the appropriate app and executing it
    pub async fn handle_cli_command(
        &self,
        command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
    ) -> bool {
        // Find the handler and clone the Arc to use outside the lock
        let handler_opt: Option<Arc<dyn CliCommandHandler>> = {
            let apps = self.apps.read().unwrap();
            let mut found_handler = None;

            for app_entry in apps.iter() {
                if let Some(handler) = &app_entry.cli_handler {
                    // Check if this matches any of the app's commands
                    let app_commands: Vec<String> = app_entry
                        .app
                        .get_cli_commands()
                        .iter()
                        .map(|cmd| cmd.get_name().to_string())
                        .collect();

                    if app_commands.contains(&command_name.to_string()) {
                        found_handler = Some(Arc::clone(handler));
                        break;
                    }
                }
            }

            found_handler
        };

        // Execute the handler outside the lock
        if let Some(handler) = handler_opt {
            handler
                .handle_command(command_name, matches, settings)
                .await;
            return true;
        }

        false
    }
}
