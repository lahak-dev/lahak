use askama::Template;
use axum::http::Uri;
use axum::response::IntoResponse;
use axum::{http::StatusCode, middleware, routing::get, Router};
use axum_login::AuthManagerLayerBuilder;
use tokio::net::TcpListener;
use tower_http::trace::TraceLayer;
use tower_sessions::cookie::time::Duration;
use tower_sessions::SessionManagerLayer;
use tower_sessions_core::Expiry;

use crate::auth;
use crate::auth::backend::Backend;
use crate::core::configuration::Settings;
use crate::core::db::{get_db_conn, ConnOpts};
use crate::core::extractors::TemplateMeta;
use crate::core::pg_store::PostgreSQLStore;
use crate::core::server::middleware::add_owasp_headers;
use crate::core::state::AppState;
use crate::core::static_file::StaticFile;

pub async fn get_listener_and_application(
    settings: &Settings,
) -> (TcpListener, Router, PostgreSQLStore) {
    let db_pool = get_db_conn(&settings.database, ConnOpts::WithDB).await;
    let app_state = AppState {
        settings: settings.clone(),
        db_pool: db_pool.clone(),
    };

    let session_store = PostgreSQLStore::new(db_pool.clone());
    let session_layer = SessionManagerLayer::new(session_store.clone())
        .with_expiry(Expiry::OnInactivity(Duration::days(14)));
    let auth_backend = Backend::new(db_pool);
    let auth_layer = AuthManagerLayerBuilder::new(auth_backend, session_layer).build();

    let mut app = Router::new()
        .route("/", get(index))
        .route("/health-check", get(|| async { StatusCode::OK }))
        .route("/static/*file", get(static_handler))
        .merge(auth::get_routes())
        .with_state(app_state)
        .layer(TraceLayer::new_for_http())
        .layer(auth_layer);

    if settings.application.production {
        app = app.layer(middleware::from_fn(add_owasp_headers));
    }

    let host = format!(
        "{}:{}",
        settings.application.host, settings.application.port,
    );
    let listener = tokio::net::TcpListener::bind(host).await.unwrap();
    (listener, app, session_store)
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
