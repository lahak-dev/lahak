//! Helpers for redirecting visitors only to local paths.

use axum::http::Uri;

/// Return a safe same-site redirect target.
///
/// The value must be an absolute path such as `/posts/42?page=2`. Absolute
/// URLs, protocol-relative URLs, backslashes, control characters, and
/// whitespace are rejected.
pub fn local_redirect_path(value: &str) -> Option<String> {
    let uri = value.parse::<Uri>().ok()?;
    if uri.scheme().is_some() || uri.authority().is_some() {
        return None;
    }
    let path = uri.path_and_query()?.as_str();
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\\')
        || path.chars().any(char::is_control)
        || path.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some(path.to_owned())
}

/// Percent-encode a value for use as a query-string parameter.
pub fn encode_query_value(value: &str) -> String {
    use std::fmt::Write as _;

    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::{encode_query_value, local_redirect_path};

    #[test]
    fn local_paths_are_accepted() {
        assert_eq!(local_redirect_path("/"), Some("/".to_owned()));
        assert_eq!(
            local_redirect_path("/posts/42?page=2"),
            Some("/posts/42?page=2".to_owned())
        );
    }

    #[test]
    fn absolute_and_protocol_relative_urls_are_rejected() {
        assert_eq!(local_redirect_path("https://example.com/"), None);
        assert_eq!(local_redirect_path("//example.com/"), None);
        assert_eq!(local_redirect_path("javascript:alert(1)"), None);
        assert_eq!(local_redirect_path("/\\example.com"), None);
        assert_eq!(local_redirect_path("/path\r\nX-Test: injected"), None);
        assert_eq!(local_redirect_path("relative/path"), None);
    }

    #[test]
    fn query_values_are_percent_encoded() {
        assert_eq!(encode_query_value("/"), "%2F");
        assert_eq!(
            encode_query_value("/posts/42?page=2"),
            "%2Fposts%2F42%3Fpage%3D2"
        );
        assert_eq!(encode_query_value("abc-_.~"), "abc-_.~");
        assert_eq!(encode_query_value("a b"), "a%20b");
    }
}
