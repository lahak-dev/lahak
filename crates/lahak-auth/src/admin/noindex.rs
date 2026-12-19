//! Keep search engines from indexing the admin site.

use axum::extract::Request;
use axum::http::header::{HeaderMap, HeaderValue};
use axum::http::HeaderName;
use axum::middleware::Next;
use axum::response::Response;

const X_ROBOTS_TAG: HeaderName = HeaderName::from_static("x-robots-tag");
/// `X-Robots-Tag` value sent on admin responses.
pub const ADMIN_ROBOTS_TAG: &str = "noindex, nofollow";

/// Add an `X-Robots-Tag` header to admin responses so search engines do not
/// index them, without advertising the configured admin path in robots.txt.
pub fn apply_admin_noindex_headers(headers: &mut HeaderMap) {
    headers.insert(X_ROBOTS_TAG, HeaderValue::from_static(ADMIN_ROBOTS_TAG));
}

/// Middleware that adds an `X-Robots-Tag` header to admin responses.
pub async fn add_admin_noindex(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    apply_admin_noindex_headers(response.headers_mut());
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::{middleware, routing::get, Router};
    use tower::ServiceExt;

    #[test]
    fn admin_noindex_header_is_set() {
        let mut headers = HeaderMap::new();
        apply_admin_noindex_headers(&mut headers);
        assert_eq!(
            headers
                .get("x-robots-tag")
                .and_then(|value| value.to_str().ok()),
            Some(ADMIN_ROBOTS_TAG)
        );
    }

    #[tokio::test]
    async fn admin_noindex_middleware_sets_header_on_responses() {
        let app = Router::new()
            .route("/admin", get(|| async { "ok" }))
            .layer(middleware::from_fn(add_admin_noindex));
        let response = app
            .oneshot(
                axum::http::Request::builder()
                    .uri("/admin")
                    .body(Body::empty())
                    .expect("valid request"),
            )
            .await
            .expect("middleware response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get("x-robots-tag")
                .and_then(|value| value.to_str().ok()),
            Some(ADMIN_ROBOTS_TAG)
        );
    }
}
