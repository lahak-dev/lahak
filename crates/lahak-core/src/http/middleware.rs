use super::owasp_headers;
use axum::extract::Request;
use axum::middleware::Next;
use axum::response::Response;

/// Add the default production security headers to every response.
pub async fn add_owasp_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    for (name, value) in owasp_headers::headers().into_iter() {
        headers.append(name.unwrap(), value);
    }
    response
}
