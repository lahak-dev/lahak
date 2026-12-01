//! The {{project-name}} application module.

mod routes;

use crate::core::app::AppRegistration;
use axum::{routing::get, Router};

/// Register the {{project-name}} app and its routes.
pub fn register() -> AppRegistration {
    AppRegistration::new(
        "{{project-name}}",
        "/{{project-name}}",
        Router::new().route("/", get(routes::index)),
    )
}
