use axum::{middleware, Router};
use axum_csrf::{CsrfConfig, CsrfLayer};
use axum_embed::ServeEmbed;
use axum_login::AuthManagerLayerBuilder;
use clap::Command;
#[cfg(feature = "admin")]
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::trace::{self, TraceLayer};
use tower_livereload::LiveReloadLayer;
use tower_sessions::cookie::time::Duration;
use tower_sessions::SessionManagerLayer;
use tower_sessions_core::Expiry;
use tower_sessions_sqlx_store::PostgresStore;
use tracing::Level;

use crate::{auth, homepage_and_health};
use lahak_auth::backend::Backend;
use lahak_core::app::{AppRegistration, CliCommandRegistry, HostCliCommandHandler};
use lahak_core::configuration::Settings;
use lahak_core::db::{get_db_conn, ConnOpts};
use lahak_core::http::middleware::add_owasp_headers;
use lahak_core::http::trailing_slash::{self, TrailingSlash};
use lahak_core::state::AppState;
use lahak_core::static_assets::CoreAssets;

struct RunServerCommand;

#[async_trait::async_trait]
impl HostCliCommandHandler for RunServerCommand {
    async fn handle_command(
        &self,
        _command_name: &str,
        _matches: &clap::ArgMatches,
        settings: &Settings,
        _registrations: &[AppRegistration],
    ) {
        let (listener, app, session_store) = get_listener_and_application(settings).await;
        lahak_core::cli::run_server::run_server(settings, listener, app, session_store).await;
    }
}

/// Register the host's server command, whose handler builds this app's server.
pub fn register_cli_commands(registry: &mut CliCommandRegistry) {
    registry.register(
        Command::new("run-server").about("Run the http server"),
        RunServerCommand,
    );
}

pub async fn get_listener_and_application(
    settings: &Settings,
) -> (TcpListener, Router, PostgresStore) {
    let db_pool = get_db_conn(&settings.database, ConnOpts::WithDB).await;
    let session_store = PostgresStore::new(db_pool.clone());
    let session_layer = SessionManagerLayer::new(session_store.clone())
        .with_expiry(Expiry::OnInactivity(Duration::days(14)));
    let auth_backend = Backend::new(db_pool.clone());
    let auth_layer = AuthManagerLayerBuilder::new(auth_backend, session_layer.clone()).build();

    let static_assets = ServeEmbed::<CoreAssets>::new();
    let csrf_layer = CsrfLayer::new(CsrfConfig::default());
    let registrations = register_apps();

    let app_state = AppState {
        settings: settings.clone(),
        db_pool: db_pool.clone(),
        supported_languages: AppState::supported_languages(settings),
    };

    let routes = lahak_core::app::get_routes(&registrations);
    #[cfg(feature = "admin")]
    let routes = routes.merge(get_admin_routes(settings, &registrations));

    let slash_middleware = TrailingSlash::from_routes(
        routes.clone(),
        app_state.clone(),
        settings.application.append_slash,
    );

    let mut app = Router::new()
        .merge(routes)
        .merge(lahak_core::static_assets::get_static_routes(&registrations))
        .fallback_service(static_assets)
        .with_state(app_state)
        .layer(middleware::from_fn_with_state(
            slash_middleware,
            trailing_slash::redirect,
        ))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(trace::DefaultMakeSpan::new().level(Level::INFO))
                .on_response(trace::DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(session_layer)
        .layer(middleware::from_fn(auth::template_user))
        .layer(auth_layer)
        .layer(csrf_layer)
        .layer(LiveReloadLayer::new());

    // tokio::spawn(async move {
    lahak_core::app::ensure_permissions(db_pool, &registrations).await;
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

pub fn register_apps() -> Vec<AppRegistration> {
    let registrations = vec![homepage_and_health::register(), auth::register()];
    lahak_core::app::validate_registrations(&registrations).expect("invalid app registrations");
    registrations
}

#[cfg(feature = "admin")]
fn get_admin_routes(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> Router<lahak_core::state::AppState> {
    use axum::Extension;
    use axum_login::predicate_required;
    use lahak_admin::AdminSite;
    use lahak_core::{admin::AdminAuthorizer, i18n::AppTranslationContext, state::AppState};

    let site = registrations
        .iter()
        .flat_map(|registration| registration.admin_modules())
        .fold(AdminSite::default(), |site, module| {
            site.register(module.as_ref())
        });
    let authorizer: Arc<dyn AdminAuthorizer> = Arc::new(lahak_auth::admin::AuthAdminAuthorizer);
    let routes = site
        .routes()
        .layer(Extension(authorizer))
        .layer(Extension(AppTranslationContext::new(
            "auth-admin".to_owned(),
            Some(&*lahak_admin::LOCALES),
        )))
        .layer(predicate_required!(
            lahak_auth::admin::can_connect_to_admin,
            lahak_auth::routes::create_redirect_for_login()
        ));
    Router::<AppState>::new().nest(&settings.application.admin_url, routes)
}
