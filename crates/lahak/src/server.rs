//! Default server assembly shared by Lahak applications.

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::{middleware, Extension, Router};
use axum_csrf::{CsrfConfig, CsrfLayer, SameSite};
use clap::{Arg, ArgAction, Command};
use tokio::net::TcpListener;
use tower_http::trace::{self, TraceLayer};
use tower_livereload::LiveReloadLayer;
use tower_sessions::cookie::{time::Duration, SameSite as SessionSameSite};
use tower_sessions::SessionManagerLayer;
use tower_sessions_core::Expiry;
use tower_sessions_sqlx_store::PostgresStore;
use tracing::Level;

use lahak_auth::backend::{AuthConfig, DatabaseBackend};
use lahak_core::app::{AppRegistration, CliCommandRegistry, HostCliCommandHandler};
use lahak_core::checks::{fails_at, CheckLevel};
use lahak_core::configuration::Settings;
use lahak_core::csrf::{csrf_cookie_name, derive_csrf_fallbacks, derive_csrf_material};
use lahak_core::db::{get_db_conn, ConnOpts};
use lahak_core::http::host_validation::{validate_host, AllowedHosts};
use lahak_core::http::language_prefix::{self, LanguagePrefix};
use lahak_core::http::middleware::add_owasp_headers;
use lahak_core::http::trailing_slash::{self, TrailingSlash};
use lahak_core::mail::{build_mailers, Mailers};
use lahak_core::state::AppState;
use lahak_core::urls::{join_root, UrlRegistry};

/// Build the default Lahak application router.
///
/// The returned router is not served yet; callers can pass it to
/// [`lahak_core::cli::run_server::run_server`] or serve it themselves. This is
/// also the entry point used by integration tests that need a live app.
///
/// The default mailer is built from [`Settings::email`]. Use
/// [`build_application_with_mailers`] to inject a different mailer, such as an
/// in-memory mailer in tests.
pub async fn build_application(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> (TcpListener, Router, PostgresStore) {
    if let Err(error) = settings.validate() {
        panic!("invalid application settings: {error}");
    }

    let mailers = build_mailers(&settings.email)
        .unwrap_or_else(|error| panic!("could not build email mailers: {error}"));
    build_application_with_mailers(settings, registrations, mailers).await
}

/// Build the default Lahak application router with explicit mailers.
///
/// This is useful for tests that need to capture outgoing email and for hosts
/// that configure mailers programmatically.
pub async fn build_application_with_mailers(
    settings: &Settings,
    registrations: &[AppRegistration],
    mailers: Mailers,
) -> (TcpListener, Router, PostgresStore) {
    if let Err(error) = settings.validate() {
        panic!("invalid application settings: {error}");
    }

    let db_pool = get_db_conn(&settings.database, ConnOpts::WithDB).await;
    let session_store = PostgresStore::new(db_pool.clone());
    let session_cookie_name = if settings.application.production {
        "__Host-lahak_session"
    } else {
        "lahak_session"
    };
    let session_layer = SessionManagerLayer::new(session_store.clone())
        .with_name(session_cookie_name)
        .with_secure(settings.application.production)
        .with_http_only(true)
        .with_same_site(SessionSameSite::Strict)
        .with_path("/")
        .with_expiry(Expiry::OnInactivity(Duration::days(14)));
    let auth_config = AuthConfig::single(Arc::new(DatabaseBackend::new(db_pool.clone())));

    let mut csrf_config = CsrfConfig::default()
        .with_secure(settings.application.production)
        .with_cookie_same_site(SameSite::Strict)
        .with_prefix_with_host(settings.application.production);

    if let Some(secret) = settings.application.secret_key.as_deref() {
        let material = derive_csrf_material(secret)
            .expect("validated application.secret_key must derive CSRF material");
        csrf_config = csrf_config
            .with_key(Some(material.key))
            .with_salt(material.salt);
    }

    let csrf_layer = CsrfLayer::new(csrf_config);
    let csrf_fallbacks = derive_csrf_fallbacks(
        &settings.application.secret_key_fallbacks,
        &csrf_cookie_name(settings.application.production),
    )
    .expect("validated application.secret_key_fallbacks must derive CSRF material");

    let mut template_meta_providers: Vec<Arc<dyn lahak_core::extractors::TemplateMetaProvider>> =
        Vec::new();
    if settings.i18n.enabled {
        template_meta_providers.push(Arc::new(lahak_core::i18n::I18nProvider));
    }
    template_meta_providers.extend(
        registrations
            .iter()
            .flat_map(|app| app.template_meta_providers().iter().cloned()),
    );

    let supported_languages = AppState::supported_languages(settings);
    let language_urls = Arc::new(
        lahak_core::i18n::LanguageUrlCatalog::new(&settings.i18n, &supported_languages)
            .unwrap_or_else(|error| panic!("invalid language URL configuration: {error}")),
    );
    let app_state = AppState {
        settings: settings.clone(),
        db_pool: db_pool.clone(),
        supported_languages,
        language_urls,
        template_meta_providers: Arc::new(template_meta_providers),
        mailers,
        urls: Arc::new(build_url_registry(settings, registrations)),
    };

    lahak_core::i18n::validate_language_prefixes(settings, &app_state.language_urls, registrations)
        .unwrap_or_else(|error| panic!("invalid language URL configuration: {error}"));

    let app_routes = lahak_core::app::get_routes(registrations);
    let language_prefix = LanguagePrefix::from_routes(
        app_routes.clone(),
        app_state.clone(),
        (*app_state.language_urls).clone(),
    );
    let mut routes = lahak_core::i18n::localize_routes(app_routes, &app_state);
    if settings.i18n.enabled {
        routes = routes.merge(lahak_core::i18n::routes());
    }
    #[cfg(feature = "admin")]
    let routes = routes.merge(lahak_auth::admin::mount_admin(settings, registrations));

    let slash_middleware = TrailingSlash::from_routes(
        routes.clone(),
        app_state.clone(),
        settings.application.append_slash,
    );

    let mut app = Router::new()
        .merge(routes)
        .merge(lahak_core::static_assets::get_static_routes(registrations))
        .fallback(lahak_core::static_assets::serve_core_asset)
        .with_state(app_state)
        .layer(DefaultBodyLimit::max(
            settings.application.max_request_body_bytes,
        ))
        .layer(middleware::from_fn_with_state(
            slash_middleware,
            trailing_slash::redirect,
        ))
        .layer(middleware::from_fn_with_state(
            language_prefix,
            language_prefix::redirect,
        ))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(trace::DefaultMakeSpan::new().level(Level::INFO))
                .on_response(trace::DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(middleware::from_fn_with_state(
            auth_config,
            lahak_auth::session::load_auth_session,
        ))
        .layer(session_layer)
        .layer(csrf_layer);

    if !csrf_fallbacks.is_empty() {
        app = app.layer(Extension(Arc::new(csrf_fallbacks)));
    }

    let allowed_hosts = AllowedHosts::new(&settings.application.allowed_hosts);
    if !allowed_hosts.is_empty() {
        app = app.layer(middleware::from_fn_with_state(allowed_hosts, validate_host));
    }

    if settings.application.debug && !settings.application.production {
        app = app.layer(LiveReloadLayer::new());
    }

    lahak_core::app::ensure_permissions(db_pool, registrations).await;

    if settings.application.production {
        app = app.layer(middleware::from_fn(add_owasp_headers));
    }

    let host = format!(
        "{}:{}",
        settings.application.host, settings.application.port,
    );
    let listener = TcpListener::bind(host).await.unwrap();
    (listener, app, session_store)
}

/// Build the route manifest used for URL reversing.
///
/// App routes are namespaced by app ID. Framework-owned routes use the
/// reserved `i18n:` and `admin:` namespaces.
fn build_url_registry(settings: &Settings, registrations: &[AppRegistration]) -> UrlRegistry {
    #[cfg(not(feature = "admin"))]
    let _ = settings;

    let mut urls = UrlRegistry::from_registrations(registrations)
        .unwrap_or_else(|error| panic!("invalid app route manifest: {error}"));

    urls.insert_manifest("i18n", &lahak_core::i18n::route_manifest())
        .unwrap_or_else(|error| panic!("invalid i18n route manifest: {error}"));

    #[cfg(feature = "admin")]
    {
        urls.insert_manifest_at(
            "admin",
            &settings.application.admin_url,
            &lahak_admin::admin::route_manifest(registrations),
        )
        .unwrap_or_else(|error| panic!("invalid admin route manifest: {error}"));
    }

    urls
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RouteListing {
    name: Option<String>,
    path: String,
}

/// Collect every route Lahak can introspect.
///
/// App routes come from their route manifests, including unnamed routes
/// recorded by [`AppRouter`](lahak_core::urls::AppRouter). Framework-owned
/// routes are added for the same integrations that the default server mounts.
fn build_route_catalog(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> Vec<RouteListing> {
    let mut routes = Vec::new();

    for app in registrations {
        for route in app.url_routes().routes() {
            routes.push(RouteListing {
                name: Some(format!("{}:{}", app.id(), route.name())),
                path: join_root(app.url_root(), route.path()),
            });
        }
        for path in app.url_routes().unnamed_routes() {
            routes.push(RouteListing {
                name: None,
                path: join_root(app.url_root(), path),
            });
        }
    }

    if settings.i18n.enabled {
        for route in lahak_core::i18n::route_manifest().routes() {
            routes.push(RouteListing {
                name: Some(format!("i18n:{}", route.name())),
                path: route.path().to_owned(),
            });
        }
    }

    #[cfg(feature = "admin")]
    {
        for route in lahak_admin::admin::route_manifest(registrations).routes() {
            routes.push(RouteListing {
                name: Some(format!("admin:{}", route.name())),
                path: join_root(&settings.application.admin_url, route.path()),
            });
        }
    }

    if registrations
        .iter()
        .any(|app| app.static_assets().is_some() || !app.named_static_assets().is_empty())
    {
        routes.push(RouteListing {
            name: None,
            path: "/static/{app_id}/{*path}".to_owned(),
        });
    }

    routes
}

fn print_routes(routes: &[RouteListing]) {
    let name_width = routes
        .iter()
        .map(|route| route.name.as_deref().unwrap_or("-").chars().count())
        .max()
        .unwrap_or(0)
        .max("NAME".len());

    println!("{:<name_width$}  PATH", "NAME");
    for route in routes {
        println!(
            "{:<name_width$}  {}",
            route.name.as_deref().unwrap_or("-"),
            route.path
        );
    }

    let named = routes.iter().filter(|route| route.name.is_some()).count();
    let unnamed = routes.len() - named;
    println!();
    println!("{} routes ({named} named, {unnamed} unnamed)", routes.len());
}

struct ShowRoutesCommand;

#[async_trait::async_trait]
impl HostCliCommandHandler for ShowRoutesCommand {
    async fn handle_command(
        &self,
        _command_name: &str,
        _matches: &clap::ArgMatches,
        settings: &Settings,
        registrations: &[AppRegistration],
    ) {
        print_routes(&build_route_catalog(settings, registrations));
    }
}

struct RunServerCommand;
#[async_trait::async_trait]
impl HostCliCommandHandler for RunServerCommand {
    async fn handle_command(
        &self,
        _command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
        registrations: &[AppRegistration],
    ) {
        if !matches.get_flag("skip-checks") {
            let strict = matches.get_flag("strict");
            let messages = crate::checks::run_server_checks(
                settings,
                registrations,
                strict || settings.application.production,
            )
            .await;
            if !messages.is_empty() {
                crate::checks::print_check_messages(&messages);
            }
            let fail_level = if strict {
                CheckLevel::Warning
            } else {
                CheckLevel::Error
            };
            if fails_at(&messages, fail_level) {
                std::process::exit(1);
            }
        }

        let (listener, app, session_store) = build_application(settings, registrations).await;
        lahak_core::cli::run_server::run_server(settings, listener, app, session_store).await;
    }
}

/// Register the framework's CLI commands.
///
/// Applications using [`crate::run!`] do not need to call this directly.
pub fn register_cli_commands(registry: &mut CliCommandRegistry) {
    registry.register(
        Command::new("run-server")
            .about("Run the http server")
            .arg(
                Arg::new("skip-checks")
                    .long("skip-checks")
                    .action(ArgAction::SetTrue)
                    .help("Skip project checks before starting the server"),
            )
            .arg(
                Arg::new("strict")
                    .long("strict")
                    .action(ArgAction::SetTrue)
                    .help("Run deployment checks and fail on warnings"),
            ),
        RunServerCommand,
    );
    registry.register(
        Command::new("show-routes").about("List registered routes"),
        ShowRoutesCommand,
    );
    registry.register(crate::checks::check_command(), crate::checks::CheckCommand);
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use lahak_core::app::AppRegistration;
    use lahak_core::configuration::Settings;
    use lahak_core::state::AppState;
    use lahak_core::urls::RouteManifest;

    use super::{build_route_catalog, RouteListing};

    fn listing(name: Option<&str>, path: &str) -> RouteListing {
        RouteListing {
            name: name.map(str::to_owned),
            path: path.to_owned(),
        }
    }

    #[test]
    fn catalog_lists_named_and_unnamed_app_routes() {
        let app = AppRegistration::new("blog", "/blog", Router::<AppState>::new()).with_url_routes(
            RouteManifest::new()
                .route("post_detail", "/posts/{post_id}")
                .unnamed("/health"),
        );
        let mut settings = Settings::default();
        settings.i18n.enabled = false;

        let routes = build_route_catalog(&settings, &[app]);

        assert_eq!(
            routes[..2],
            [
                listing(Some("blog:post_detail"), "/blog/posts/{post_id}"),
                listing(None, "/blog/health"),
            ]
        );
    }

    #[test]
    fn catalog_includes_i18n_only_when_enabled() {
        let mut settings = Settings::default();
        settings.i18n.enabled = false;
        assert!(!build_route_catalog(&settings, &[])
            .iter()
            .any(|route| route.name.as_deref() == Some("i18n:set_language")));

        settings.i18n.enabled = true;
        assert!(build_route_catalog(&settings, &[])
            .contains(&listing(Some("i18n:set_language"), "/i18n/language")));
    }

    #[cfg(feature = "admin")]
    #[test]
    fn catalog_includes_admin_routes() {
        let mut settings = Settings::default();
        settings.i18n.enabled = false;

        let routes = build_route_catalog(&settings, &[]);

        assert_eq!(
            routes,
            [listing(
                Some("admin:index"),
                settings.application.admin_url.as_str()
            )]
        );
    }
}
