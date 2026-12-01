//! Redirect requests to the registered trailing-slash variant of a route.
//!
//! Axum matches route paths literally, so a route registered at `/posts/` does
//! not match `/posts`. This middleware makes both forms work by checking
//! whether the alternate path is registered and redirecting to it when it is.

use axum::{
    body::Body,
    extract::{Request, State},
    http::{Method, StatusCode, Uri},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
    Router,
};
use tower::ServiceExt;

const PROBE_METHOD: &[u8] = b"LAHAK-PROBE";

/// State for [`redirect`].
///
/// `probe` must be a router built from the same routes as the router this
/// middleware is installed on, with its state already applied.
#[derive(Clone)]
pub struct TrailingSlash {
    probe: Router,
    enabled: bool,
}

impl TrailingSlash {
    /// Create the middleware from a probe router.
    pub fn new(probe: Router, enabled: bool) -> Self {
        Self { probe, enabled }
    }

    /// Build a probe from a route tree and its state.
    pub fn from_routes<S>(routes: Router<S>, state: S, enabled: bool) -> Self
    where
        S: Clone + Send + Sync + 'static,
    {
        Self::new(routes.reset_fallback().with_state(state), enabled)
    }

    async fn path_exists(&self, path: &str) -> bool {
        let request = Request::builder()
            .method(Method::from_bytes(PROBE_METHOD).expect("valid probe method"))
            .uri(path)
            .body(Body::empty())
            .expect("valid probe request");

        match self.probe.clone().oneshot(request).await {
            // Axum responds with 405 for a matching path used with an unknown
            // method, and 404 when no route matches. This lets us check route
            // existence without invoking the route's GET/POST handler.
            Ok(response) => response.status() != StatusCode::NOT_FOUND,
            Err(_) => false,
        }
    }
}

/// Redirect a request to its alternate trailing-slash form when it exists.
///
/// Install with [`axum::middleware::from_fn_with_state`], passing a
/// [`TrailingSlash`] value as the middleware state.
pub async fn redirect(
    State(trailing_slash): State<TrailingSlash>,
    request: Request,
    next: Next,
) -> Response {
    let uri = request.uri().clone();
    let path = uri.path().to_owned();
    let response = next.run(request).await;

    if !trailing_slash.enabled || response.status() != StatusCode::NOT_FOUND {
        return response;
    }

    let Some(alternate) = alternate_path(&path) else {
        return response;
    };

    // Don't rewrite a deliberate 404 from a handler that did match.
    if trailing_slash.path_exists(&path).await {
        return response;
    }

    if !trailing_slash.path_exists(&alternate).await {
        return response;
    }

    let location = location(&uri, &alternate);
    Redirect::permanent(&location).into_response()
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

fn location(uri: &Uri, alternate: &str) -> String {
    match uri.query() {
        Some(query) if !query.is_empty() => format!("{alternate}?{query}"),
        _ => alternate.to_owned(),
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

    use super::{alternate_path, redirect, TrailingSlash};

    fn app(routes: Router, enabled: bool) -> Router {
        let probe = routes.clone().reset_fallback();
        routes.layer(middleware::from_fn_with_state(
            TrailingSlash::new(probe, enabled),
            redirect,
        ))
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

    #[test]
    fn alternate_path_toggles_the_trailing_slash() {
        assert_eq!(alternate_path("/posts").as_deref(), Some("/posts/"));
        assert_eq!(alternate_path("/posts/").as_deref(), Some("/posts"));
        assert_eq!(alternate_path("/posts///").as_deref(), Some("/posts"));
        assert_eq!(alternate_path("/"), None);
        assert_eq!(alternate_path(""), None);
    }

    #[tokio::test]
    async fn redirects_to_a_registered_slash_route() {
        let app = app(
            Router::new().route("/posts/", get(|| async { "posts" })),
            true,
        );

        let response = request(app, "/posts").await;

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[LOCATION], "/posts/");
    }

    #[tokio::test]
    async fn redirects_to_a_registered_no_slash_route() {
        let app = app(
            Router::new().route("/posts", get(|| async { "posts" })),
            true,
        );

        let response = request(app, "/posts/").await;

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[LOCATION], "/posts");
    }

    #[tokio::test]
    async fn redirects_dynamic_routes() {
        let app = app(
            Router::new().route("/posts/{post_id}", get(|| async { "post" })),
            true,
        );

        let response = request(app, "/posts/42/").await;

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[LOCATION], "/posts/42");
    }

    #[tokio::test]
    async fn preserves_the_query_string() {
        let app = app(
            Router::new().route("/posts", get(|| async { "posts" })),
            true,
        );

        let response = request(app, "/posts/?page=2").await;

        assert_eq!(response.status(), StatusCode::PERMANENT_REDIRECT);
        assert_eq!(response.headers()[LOCATION], "/posts?page=2");
    }

    #[tokio::test]
    async fn exact_matches_are_not_redirected() {
        let app = app(
            Router::new().route("/posts", get(|| async { "posts" })),
            true,
        );

        let response = request(app, "/posts").await;

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn unknown_paths_stay_not_found() {
        let app = app(
            Router::new().route("/posts", get(|| async { "posts" })),
            true,
        );

        let response = request(app, "/missing/").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn disabled_middleware_leaves_paths_unchanged() {
        let app = app(
            Router::new().route("/posts/", get(|| async { "posts" })),
            false,
        );

        let response = request(app, "/posts").await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
