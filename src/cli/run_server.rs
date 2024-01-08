use tokio::net::TcpListener;

use crate::core::configuration::Settings;
use crate::core::telemetry::{get_subscriber, init_subscriber};

/// Runs the `dump-config` cli command
pub async fn run_server(settings: &Settings, listener: TcpListener, app: axum::Router) {
    let subscriber = get_subscriber("lahak=info,tower_http=trace,axum::rejection=trace".into());
    init_subscriber(subscriber);
    tracing::info!(
        "listening on {}, debug: {}, production: {}",
        listener.local_addr().unwrap(),
        settings.application.debug,
        settings.application.production,
    );
    axum::serve(listener, app).await.unwrap();
}
