use std::sync::Arc;

use axum::{
    extract::Request,
    http::StatusCode,
    middleware::{self, Next},
    response::Response,
    routing::get,
    Router,
};
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;

use crate::{
    core::{
        configuration::Settings,
        telemetry::{get_subscriber, init_subscriber},
    },
    owasp_headers,
};

struct AppState {
    settings: Settings,
}

async fn add_owasp_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    for (name, value) in owasp_headers::headers().into_iter() {
        headers.append(name.unwrap(), value);
    }
    response
}

pub async fn get_listener_and_application(settings: &Settings) -> (TcpListener, Router) {
    let app_state = Arc::new(AppState {
        settings: settings.clone(),
    });
    let mut app = Router::new()
        .route("/", get(index))
        .route("/health-check", get(|| async { StatusCode::OK }))
        .with_state(app_state)
        .layer(TraceLayer::new_for_http());

    if settings.application.production {
        app = app.layer(middleware::from_fn(add_owasp_headers));
    }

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
