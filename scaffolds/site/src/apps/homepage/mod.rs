//! The site homepage and health check.

mod routes;

use crate::core::app::AppRegistration;
use axum::{http::StatusCode, routing::get, Router};

/// Register the homepage and health-check routes.
pub fn register() -> AppRegistration {
    AppRegistration::new(
        "homepage",
        "",
        Router::new()
            .route("/", get(routes::index))
            .route("/health-check", get(StatusCode::OK)),
    )
}
