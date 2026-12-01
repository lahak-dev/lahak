mod routes;

use axum::{http::request::Parts, http::StatusCode, routing::get};

use lahak::core::app::AppRegistration;
use lahak::core::extractors::{TemplateMetaExtensions, TemplateMetaProvider};
use lahak::core::state::AppState;
use lahak::core::urls::AppRouter;

/// Example of a globally contributed template metadata value.
#[derive(Clone, Debug)]
pub struct DemoTemplateMeta {
    /// Greeting rendered by the demo templates.
    pub greeting: String,
}

/// Template metadata provider that contributes [`DemoTemplateMeta`].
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

/// Register the demo homepage, health check, and language route.
pub fn register() -> AppRegistration {
    let (routes, url_routes) = AppRouter::new()
        .route("index", "/", get(routes::index))
        .route_unnamed("/current-language", get(routes::current_language))
        .route_unnamed("/health-check", get(StatusCode::OK))
        .into_parts();

    AppRegistration::new("homepage", "", routes)
        .with_url_routes(url_routes)
        .with_template_meta_provider(DemoTemplateMetaProvider)
}
