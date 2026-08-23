use axum::{middleware, Router};
use axum_csrf::{CsrfConfig, CsrfLayer};
use axum_embed::ServeEmbed;
use axum_login::AuthManagerLayerBuilder;
use tokio::net::TcpListener;
use tower_http::trace::{self, TraceLayer};
use tower_livereload::LiveReloadLayer;
use tower_sessions::cookie::time::Duration;
use tower_sessions::SessionManagerLayer;
use tower_sessions_core::Expiry;
use tower_sessions_sqlx_store::PostgresStore;
use tracing::Level;

use crate::auth::backend::Backend;
use crate::core::admin;
use crate::core::app::AppRegistry;
use crate::core::configuration::Settings;
use crate::core::db::{get_db_conn, ConnOpts};
use crate::core::http::middleware::add_owasp_headers;
use crate::core::state::AppState;
use crate::core::static_file::Assets;
use crate::{auth, homepage_and_health};

pub async fn get_listener_and_application(
    settings: &Settings,
) -> (TcpListener, Router, PostgresStore) {
    let db_pool = get_db_conn(&settings.database, ConnOpts::WithDB).await;
    let session_store = PostgresStore::new(db_pool.clone());
    let session_layer = SessionManagerLayer::new(session_store.clone())
        .with_expiry(Expiry::OnInactivity(Duration::days(14)));
    let auth_backend = Backend::new(db_pool.clone());
    let auth_layer = AuthManagerLayerBuilder::new(auth_backend, session_layer.clone()).build();

    let static_assets = ServeEmbed::<Assets>::new();
    let csrf_layer = CsrfLayer::new(CsrfConfig::default());
    let mut app_registry = AppRegistry::default();
    regiser_apps(settings, &mut app_registry);

    let app_state = AppState {
        settings: settings.clone(),
        db_pool: db_pool.clone(),
        registry: app_registry.clone(),
    };

    let mut app = Router::new()
        .merge(app_registry.get_routes())
        .fallback_service(static_assets)
        .with_state(app_state)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(trace::DefaultMakeSpan::new().level(Level::INFO))
                .on_response(trace::DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(session_layer)
        .layer(auth_layer)
        .layer(csrf_layer)
        .layer(LiveReloadLayer::new());

    // tokio::spawn(async move {
    app_registry.ensure_permissions(db_pool).await;
    // });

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

pub fn regiser_apps(settings: &Settings, registry: &mut AppRegistry) {
    registry.register(
        "".to_string(),
        Box::new(homepage_and_health::HomeApp::default()),
    );
    registry.register("/auth".to_string(), Box::new(auth::AuthApp::default()));
    let admin_site = admin::AdminSite::new()
        .register::<auth::admin::UserAdmin>()
        .register::<auth::admin::GroupAdmin>();
    registry.register(
        settings.application.admin_url.clone(),
        Box::new(admin::AdminApp::new(admin_site)),
    );
}
