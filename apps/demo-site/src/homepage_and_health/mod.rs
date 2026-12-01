mod routes;

use axum::{http::request::Parts, http::StatusCode, routing::get, Router};

use lahak::core::app::AppRegistration;
use lahak::core::extractors::{TemplateMetaExtensions, TemplateMetaProvider};
use lahak::core::state::AppState;
use lahak::core::urls::RouteManifest;

/// Example of a globally contributed template metadata value.
#[derive(Clone, Debug)]
pub struct DemoTemplateMeta {
    pub greeting: String,
}

pub struct DemoTemplateMetaProvider;

#[async_trait::async_trait]
impl TemplateMetaProvider for DemoTemplateMetaProvider {
    async fn contribute(
        &self,
        _state: &AppState,
        _parts: &Parts,
        extensions: &mut TemplateMetaExtensions,
    ) {
        extensions.insert(DemoTemplateMeta {
            greeting: "Hello from a template metadata provider".to_owned(),
        });
    }
}

pub fn register() -> AppRegistration {
    AppRegistration::new(
        "homepage",
        "",
        Router::new()
            .route("/", get(routes::index))
            .route("/current-language", get(routes::current_language))
            .route("/health-check", get(StatusCode::OK)),
    )
    .with_url_routes(RouteManifest::new().route("index", "/"))
    .with_template_meta_provider(DemoTemplateMetaProvider)
}
