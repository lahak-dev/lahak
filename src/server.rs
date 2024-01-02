use axum::{routing::get, Router};
use tower_http::trace::TraceLayer;

use crate::{
    configuration::Settings,
    core::telemetry::{get_subscriber, init_subscriber},
};

pub async fn run_server(settings: &Settings) {
    let subscriber = get_subscriber("lahak=info,tower_http=trace,axum::rejection=trace".into());
    init_subscriber(subscriber);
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
