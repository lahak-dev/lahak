use axum::{routing::get, Router};

use crate::configuration::Settings;

pub async fn run_server(settings: &Settings) {
    let app = Router::new().route("/", get(index));

    let host = format!(
        "{}:{}",
        settings.application.host, settings.application.port,
    );
    let listener = tokio::net::TcpListener::bind(host).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn index() -> &'static str {
    "Hello world!"
}
