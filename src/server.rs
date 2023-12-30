use axum::{routing::get, Router};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::configuration::Settings;

pub async fn run_server(settings: &Settings) {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                // axum logs rejections from built-in extractors with the `axum::rejection`
                // target, at `TRACE` level. `axum::rejection=trace` enables showing those events
                "lahak=info,tower_http=trace,axum::rejection=trace".into()
            }),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();
    let app = Router::new()
        .route("/", get(index))
        .layer(TraceLayer::new_for_http());

    let host = format!(
        "{}:{}",
        settings.application.host, settings.application.port,
    );
    let listener = tokio::net::TcpListener::bind(host).await.unwrap();
    tracing::info!(
        "listening on {}, debug: {}, production: {}",
        listener.local_addr().unwrap(),
        settings.application.debug,
        settings.application.production,
    );
    axum::serve(listener, app).await.unwrap();
}

async fn index() -> &'static str {
    "Hello world!"
}
