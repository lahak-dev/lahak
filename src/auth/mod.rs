pub mod backend;
pub mod errors;
pub mod forms;
pub mod models;
mod routes;

use axum::{routing::get, Router};
pub use routes::get_routes;
use routes::{do_login, login, logout};

use crate::core::app::App;

#[derive(Default)]
pub struct AuthApp {}

impl App for AuthApp {
    fn get_routes(&self) -> axum::Router<crate::core::state::AppState> {
        Router::new()
            .route("/login", get(login).post(do_login))
            .route("/logout", get(logout))
    }
}
