//! The {{project-name}} application module.

mod routes;

use crate::core::app::AppRegistration;
use lahak::axum::{routing::get, Router};
use lahak::rust_embed;

/// Embedded styles and scripts served under `/static/{{project-name}}/`.
#[derive(rust_embed::RustEmbed, Clone)]
#[folder = "$OUT_DIR/app-assets/{{crate_name}}/"]
pub struct AppAssets;

/// Register the {{project-name}} app and its routes.
pub fn register() -> AppRegistration {
    AppRegistration::new(
        "{{project-name}}",
        "/{{project-name}}",
        Router::new().route("/", get(routes::index)),
    )
    .with_static_assets::<AppAssets>()
}
