mod routes;

use axum::{routing::get, Router};
use crate::core::app::AppRegistration;

pub fn register() -> AppRegistration {
    AppRegistration::new(
        "{{project-name}}",
        "/{{project-name}}",
        Router::new().route("/", get(routes::index)),
    )
}
