use std::sync::Arc;

use axum::{http::StatusCode, routing::get, Router};
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;

use crate::core::{
    configuration::Settings,
    telemetry::{get_subscriber, init_subscriber},
};

struct AppState {
    settings: Settings,
}

pub async fn get_listener_and_application(settings: &Settings) -> (TcpListener, Router) {
    let app_state = Arc::new(AppState {
        settings: settings.clone(),
    });
    let app = Router::new()
        .route("/", get(index))
        .route("/health-check", get(|| async { StatusCode::OK }))
        .with_state(app_state)
        .layer(TraceLayer::new_for_http());

    let host = format!(
        "{}:{}",
        settings.application.host, settings.application.port,
    );
    let listener = tokio::net::TcpListener::bind(host).await.unwrap();
    (listener, app)
}

pub async fn run_server(settings: &Settings) {
    let subscriber = get_subscriber("lahak=info,tower_http=trace,axum::rejection=trace".into());
    init_subscriber(subscriber);
    let (listener, app) = get_listener_and_application(settings).await;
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
