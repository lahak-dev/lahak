mod routes;

use axum::{http::StatusCode, routing::get, Router};

use lahak::core::app::AppRegistration;

pub fn register() -> AppRegistration {
    AppRegistration::new(
        "homepage",
        "",
        Router::new()
            .route("/", get(routes::index))
            .route("/health-check", get(StatusCode::OK)),
    )
}
