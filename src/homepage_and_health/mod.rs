mod routes;

use axum::{http::StatusCode, routing::get, Router};

use crate::core::{app::App, state::AppState};

#[derive(Default)]
pub struct HomeApp {}

impl App for HomeApp {
    fn get_routes(&self) -> axum::Router<AppState> {
        Router::new()
            .route("/", get(routes::index))
            .route("/health-check", get(|| async { StatusCode::OK }))
    }
}
