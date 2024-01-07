use askama::Template;
use axum::http::Uri;
use axum::response::IntoResponse;
use axum::{http::StatusCode, middleware, routing::get, Router};
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;

use crate::core::configuration::Settings;
use crate::core::db::{get_db_conn, ConnOpts};
use crate::core::extractors::TemplateMeta;
use crate::core::server::middleware::add_owasp_headers;
use crate::core::state::AppState;
use crate::core::static_file::StaticFile;
use crate::core::telemetry::{get_subscriber, init_subscriber};

pub async fn get_listener_and_application(settings: &Settings) -> (TcpListener, Router) {
    let app_state = AppState {
        settings: settings.clone(),
        db_pool: get_db_conn(&settings.database, ConnOpts::WithDB).await,
    };

    let mut app = Router::new()
        .route("/", get(index))
        .route("/health-check", get(|| async { StatusCode::OK }))
        .route("/static/*file", get(static_handler))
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

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate {
    meta: TemplateMeta,
}

async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}

// We use a wildcard matcher ("/static/*file") to match against everything
// within our defined assets directory. This is the directory on our Asset
// struct below, where folder = "assets/".
async fn static_handler(uri: Uri) -> impl IntoResponse {
    let mut path = uri.path().trim_start_matches('/').to_string();

    if path.starts_with("static/") {
        path = path.replace("static/", "");
    }

    StaticFile(path)
}
