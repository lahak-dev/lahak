use tokio::net::TcpListener;

use crate::core::configuration::Settings;

/// Runs the `dump-config` cli command
pub async fn run_server(settings: &Settings, listener: TcpListener, app: axum::Router) {
    tracing::info!(
        "listening on {}, debug: {}, production: {}",
        listener.local_addr().unwrap(),
        settings.application.debug,
        settings.application.production,
    );
    axum::serve(listener, app).await.unwrap();
}
