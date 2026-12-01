//! Host header validation for deployments that do not rely solely on a proxy.

use axum::extract::{Request, State};
use axum::http::{header::HOST, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Host names accepted by the framework.
#[derive(Clone, Debug)]
pub struct AllowedHosts {
    hosts: Vec<String>,
}

impl AllowedHosts {
    /// Build the allowed-host set, normalizing case, trailing dots, and ports.
    pub fn new(hosts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            hosts: hosts
                .into_iter()
                .map(|host| {
                    let host = host
                        .into()
                        .trim()
                        .trim_end_matches('.')
                        .to_ascii_lowercase();
                    host_without_port(&host).to_owned()
                })
                .filter(|host| !host.is_empty())
                .collect(),
        }
    }

    /// Return whether no hosts are configured.
    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
    }

    /// Return whether a Host header value is accepted.
    pub fn allows(&self, host: &str) -> bool {
        let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
        let without_port = host_without_port(&host);
        self.hosts.iter().any(|allowed| {
            allowed.eq_ignore_ascii_case(&host) || allowed.eq_ignore_ascii_case(without_port)
        })
    }
}

/// Reject requests whose Host header is not in [`AllowedHosts`].
pub async fn validate_host(
    State(allowed): State<AllowedHosts>,
    request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
        .or_else(|| {
            request
                .uri()
                .authority()
                .map(|authority| authority.to_string())
        });

    let Some(host) = host else {
        return (StatusCode::BAD_REQUEST, "Invalid Host header").into_response();
    };

    if allowed.allows(&host) {
        next.run(request).await
    } else {
        (StatusCode::BAD_REQUEST, "Invalid Host header").into_response()
    }
}

fn host_without_port(host: &str) -> &str {
    if let Some(end) = host.strip_prefix('[').and_then(|_| host.find(']')) {
        return &host[..=end];
    }

    match host.rsplit_once(':') {
        Some((hostname, _port)) if !hostname.contains(':') => hostname,
        _ => host,
    }
}

#[cfg(test)]
mod tests {
    use super::{host_without_port, AllowedHosts};

    #[test]
    fn hosts_match_case_insensitively_and_ignore_ports() {
        let allowed = AllowedHosts::new(["Example.COM", "example.org:8443"]);

        assert!(allowed.allows("example.com"));
        assert!(allowed.allows("EXAMPLE.COM:8000"));
        assert!(allowed.allows("example.org:8443"));
        assert!(allowed.allows("example.org"));
        assert!(!allowed.allows("evil.example"));
    }

    #[test]
    fn ipv6_hosts_keep_brackets_and_lose_the_port() {
        assert_eq!(host_without_port("[::1]:8000"), "[::1]");
        assert_eq!(host_without_port("example.com:443"), "example.com");
        assert_eq!(host_without_port("example.com"), "example.com");
    }

    #[test]
    fn trailing_dots_are_ignored() {
        let allowed = AllowedHosts::new(["example.com."]);
        assert!(allowed.allows("example.com."));
        assert!(allowed.allows("example.com"));
    }
}
