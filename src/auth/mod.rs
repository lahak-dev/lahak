pub(crate) mod admin;
pub mod backend;
mod cli;
pub mod errors;
pub mod forms;
pub mod models;
pub mod routes;

use axum::{routing::get, Router};
use routes::{do_login, login, logout};

use crate::core::app::AppRegistration;

pub fn register() -> AppRegistration {
    AppRegistration::new(
        "/auth",
        Router::new()
            .route("/login", get(login).post(do_login))
            .route("/logout", get(logout)),
    )
    .with_model_permissions(["user", "group"])
    .with_cli(cli::get_auth_commands(), cli::AuthCliHandler)
}
