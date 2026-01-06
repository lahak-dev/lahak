mod admin;
pub mod backend;
mod cli;
pub mod errors;
pub mod forms;
pub mod models;
pub mod routes;

use axum::{routing::get, Router};
use routes::{do_login, login, logout};

use crate::core::admin::module::AdminModule;
use crate::core::app::App;

#[derive(Default)]
pub struct AuthApp {}

impl App for AuthApp {
    fn get_routes(&self) -> axum::Router<crate::core::state::AppState> {
        Router::new()
            .route("/login", get(login).post(do_login))
            .route("/logout", get(logout))
    }

    fn get_models_names(&self) -> Option<Vec<String>> {
        Some(vec!["user".to_string(), "group".to_string()])
    }

    fn get_admin_modules(&self) -> Option<Vec<std::sync::Arc<dyn AdminModule>>> {
        Some(vec![
            std::sync::Arc::new(admin::UserAdmin {}),
            std::sync::Arc::new(admin::GroupAdmin {}),
        ])
    }

    fn get_cli_commands(&self) -> Vec<clap::Command> {
        cli::get_auth_commands()
    }

    fn get_cli_handler(&self) -> Option<Box<dyn crate::core::app::CliCommandHandler>> {
        Some(Box::new(cli::AuthCliHandler))
    }
}
