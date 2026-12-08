//! Canonicalize language-prefixed content URLs.
//!
//! In optional mode the default language is served without a prefix and the
//! prefixed form redirects to it. In required mode unprefixed content routes
//! redirect to the default language prefix. Framework routes such as the admin
//! site, `/i18n`, and static assets stay unprefixed.

use axum::{
    body::Body,
    extract::{Request, State},
    http::{Method, StatusCode, Uri},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    Router,
};
use tower::ServiceExt;

use crate::configuration::settings::LanguagePrefixMode;
use crate::i18n::{first_path_segment, remainder_after_first_segment, LanguageUrlCatalog};
use crate::urls::apply_language_prefix;

const PROBE_METHOD: &[u8] = b"LAHAK-PROBE";

/// State for [`redirect`].
#[derive(Clone)]
pub struct LanguagePrefix {
    probe: Router,
    catalog: LanguageUrlCatalog,
}

impl LanguagePrefix {
    /// Create the middleware from an unprefixed app route tree and its state.
    pub fn from_routes<S>(routes: Router<S>, state: S, catalog: LanguageUrlCatalog) -> Self
    where
        S: Clone + Send + Sync + 'static,
    {
        Self {
            probe: routes.reset_fallback().with_state(state),
            catalog,
        }
    }

    async fn path_exists(&self, path: &str) -> bool {
        self.probe
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::from_bytes(PROBE_METHOD).expect("valid probe method"))
                    .uri(path)
                    .body(Body::empty())
                    .expect("valid probe request"),
            )
            .await
            .map(|response| response.status() != StatusCode::NOT_FOUND)
            .unwrap_or(false)
    }

    async fn app_path_exists(&self, path: &str) -> bool {
        if self.path_exists(path).await {
            return true;
        }
        match alternate_path(path) {
            Some(alternate) => self.path_exists(&alternate).await,
            None => false,
        }
    }
}

/// Redirect a request to its canonical language-prefixed URL.
pub async fn redirect(
    State(language_prefix): State<LanguagePrefix>,
    request: Request,
    next: Next,
) -> Response {
    if language_prefix.catalog.mode() == LanguagePrefixMode::None {
        return next.run(request).await;
    }

    let uri = request.uri().clone();
    let path = uri.path();

    if let Some(segment) = first_path_segment(path) {
        if let Some(language) = language_prefix.catalog.resolve(segment) {
            let rest = remainder_after_first_segment(path, segment.len());

            if language_prefix.catalog.mode() == LanguagePrefixMode::Optional
                && language
                    .code()
                    .eq_ignore_ascii_case(language_prefix.catalog.default_code())
            {
                if language_prefix.app_path_exists(&rest).await {
                    return Redirect::permanent(&location(&uri, &rest)).into_response();
                }
                return next.run(request).await;
            }

            if !segment.eq_ignore_ascii_case(language.segment()) {
                let target = apply_language_prefix(&rest, Some(language.segment()));
                return Redirect::permanent(&location(&uri, &target)).into_response();
            }

            return next.run(request).await;
        }
    }

    if language_prefix.catalog.mode() == LanguagePrefixMode::Required
        && language_prefix.app_path_exists(path).await
    {
        if let Some(prefix) = language_prefix.catalog.default_prefix() {
            let target = apply_language_prefix(path, Some(prefix));
            return Redirect::permanent(&location(&uri, &target)).into_response();
        }
    }

    next.run(request).await
}

fn alternate_path(path: &str) -> Option<String> {
    if path.is_empty() || path == "/" {
        return None;
    }
    if path.ends_with('/') {
        let trimmed = path.trim_end_matches('/');
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    } else {
        Some(format!("{path}/"))
    }
}

fn location(uri: &Uri, path: &str) -> String {
    match uri.query() {
        Some(query) if !query.is_empty() => format!("{path}?{query}"),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{header::LOCATION, Request, StatusCode},
        middleware,
        routing::get,
        Router,
    };
    use tower::ServiceExt;

    use super::{redirect, LanguagePrefix};
    use crate::configuration::settings::{I18nSettings, LanguagePrefixMode};
    use crate::i18n::LanguageUrlCatalog;
    use crate::state::AppState;
    use fluent_templates::LanguageIdentifier;

    fn catalog(mode: LanguagePrefixMode) -> LanguageUrlCatalog {
        let languages = ["en-US", "he"]
            .into_iter()
            .map(|language| {
                (
                    language.to_owned(),
                    language.parse::<LanguageIdentifier>().unwrap(),
                )
            })
            .collect::<Vec<_>>();
        LanguageUrlCatalog::new(
            &I18nSettings {
                language_prefix: mode,
                ..I18nSettings::default()
            },
            &languages,
        )
        .unwrap()
    }

    fn app(routes: Router<AppState>, mode: LanguagePrefixMode) -> Router {
        // `LanguagePrefix` only needs the probe route tree; the actual route
        // branches are irrelevant for these redirect tests.
        let probe = routes.clone();
        let state = test_state(mode);
        let language_prefix = LanguagePrefix::from_routes(probe, state.clone(), catalog(mode));
        routes
            .with_state(state)
            .layer(middleware::from_fn_with_state(language_prefix, redirect))
    }

    fn test_state(mode: LanguagePrefixMode) -> AppState {
        // Build an AppState without touching the database. The middleware
        // never invokes handlers, so an unset pool is never used.
        let settings = crate::configuration::Settings {
            i18n: I18nSettings {
                language_prefix: mode,
                ..I18nSettings::default()
            },
            ..crate::configuration::Settings::default()
        };
        let db_pool = sqlx::PgPool::connect_lazy("postgres://localhost/lahak").unwrap();
        let supported_languages = AppState::supported_languages(&settings);
        let language_urls = std::sync::Arc::new(
            LanguageUrlCatalog::new(&settings.i18n, &supported_languages).unwrap(),
        );
        AppState {
            settings,
            db_pool,
            supported_languages,
            language_urls,
            template_meta_providers: std::sync::Arc::new(Vec::new()),
            mailers: crate::mail::Mailers::memory("Lahak <tests@example.com>")
                .expect("valid memory mailer")
                .0,
            urls: std::sync::Arc::new(crate::urls::UrlRegistry::default()),
        }
    }

    async fn request(app: Router, uri: &str) -> axum::response::Response {
        app.oneshot(
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("valid request"),
        )
        .await
        .expect("request failed")
    }

    #[tokio::test]
    async fn optional_mode_redirects_default_prefix_to_bare_url() {
        let app = app(
            Router::new().route("/posts/", get(|| async { "posts" })),
            LanguagePrefixMode::Optional,
        );

        let response = request(app, "/en/posts/").await;

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[LOCATION], "/posts/");
    }

    #[tokio::test]
    async fn required_mode_redirects_bare_routes_to_the_default_prefix() {
        let app = app(
            Router::new().route("/posts/", get(|| async { "posts" })),
            LanguagePrefixMode::Required,
        );

        let response = request(app, "/posts/?page=2").await;

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[LOCATION], "/en/posts/?page=2");
    }

    #[tokio::test]
    async fn aliases_redirect_to_the_canonical_segment() {
        let app = app(
            Router::new().route("/en/posts/", get(|| async { "posts" })),
            LanguagePrefixMode::Required,
        );

        let response = request(app, "/en-US/posts/").await;

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[LOCATION], "/en/posts/");
    }

    #[tokio::test]
    async fn unknown_unprefixed_paths_are_not_redirected() {
        let app = app(
            Router::new().route("/posts/", get(|| async { "posts" })),
            LanguagePrefixMode::Required,
        );

        let response = request(app, "/favicon.ico").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
