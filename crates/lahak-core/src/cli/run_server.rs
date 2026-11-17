use std::net::SocketAddr;

use tokio::{net::TcpListener, signal, task::AbortHandle};
use tower_sessions_core::ExpiredDeletion;
use tower_sessions_sqlx_store::PostgresStore;

use crate::configuration::Settings;

/// Runs the `dump-config` cli command
pub async fn run_server(
    settings: &Settings,
    listener: TcpListener,
    app: axum::Router,
    session_store: PostgresStore,
) {
    session_store.migrate().await.unwrap();
    tracing::info!(
        "listening on {}, debug: {}, production: {}",
        listener.local_addr().unwrap(),
        settings.application.debug,
        settings.application.production,
    );
    let deletion_task = tokio::task::spawn(
        session_store
            .clone()
            .continuously_delete_expired(tokio::time::Duration::from_secs(900)),
    );
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal(deletion_task.abort_handle()))
    .await
    .unwrap();
}

async fn shutdown_signal(deletion_task_abort_handle: AbortHandle) {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => { deletion_task_abort_handle.abort() },
        _ = terminate => { deletion_task_abort_handle.abort() },
    }
}
