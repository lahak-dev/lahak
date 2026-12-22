//! The site homepage and health check.

mod routes;

use crate::core::app::AppRegistration;
use lahak::axum::{http::StatusCode, routing::get, Router};
use lahak::rust_embed;

/// Embedded site styles and scripts served under `/static/site/`.
#[derive(rust_embed::RustEmbed, Clone)]
#[folder = "$OUT_DIR/site-assets/"]
pub struct SiteAssets;

/// Register the homepage and health-check routes.
pub fn register() -> AppRegistration {
    AppRegistration::new(
        "homepage",
        "",
        Router::new()
            .route("/", get(routes::index))
            .route("/health-check", get(StatusCode::OK)),
    )
    .with_static_assets_at::<SiteAssets>("site")
}
