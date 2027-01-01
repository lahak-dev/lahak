mod routes;

use lahak::axum::{http::StatusCode, routing::get};

use lahak::core::app::AppRegistration;
use lahak::core::urls::AppRouter;

/// Register the demo homepage, feeds, health check, and language route.
pub fn register() -> AppRegistration {
    let (routes, url_routes) = AppRouter::new()
        .route("index", "/", get(routes::index))
        .route("feed_rss", "/feed.rss", get(routes::feed_rss))
        .route("feed_atom", "/feed.atom", get(routes::feed_atom))
        .route_unnamed("/current-language", get(routes::current_language))
        .route_unnamed("/health-check", get(StatusCode::OK))
        .into_parts();

    AppRegistration::new("homepage", "", routes).with_url_routes(url_routes)
}
