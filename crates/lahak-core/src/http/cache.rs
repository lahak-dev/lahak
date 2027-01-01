//! HTTP caching validators and `Cache-Control` helpers.
//!
//! The helpers in this module implement the response side of conditional
//! requests for `GET` and `HEAD`: applications attach an [`ETag`], a
//! [`LastModified`] timestamp, or both, and [`cacheable`] answers `304 Not
//! Modified` when the request's `If-None-Match` or `If-Modified-Since`
//! validators still match.
//!
//! This is HTTP caching, not a server-side data cache. Nothing is stored by
//! Lahak: the application still renders the response, and the browser or
//! reverse proxy decides whether to reuse the body it already has. Keep
//! server-side caching (Redis, an in-process LRU, and so on) in the
//! application, where the invalidation rules live.
//!
//! # Example
//!
//! ```rust,ignore
//! use lahak::http::cache::{cacheable, CacheControl, ETag, LastModified, Validators};
//! use lahak::axum::http::HeaderMap;
//! use lahak::axum::response::Response;
//!
//! fn page(headers: HeaderMap, body: String, updated: std::time::SystemTime) -> Response {
//!     let validators = Validators::from(ETag::from_body(body.as_bytes()))
//!         .with_last_modified(LastModified::new(updated));
//!     cacheable(
//!         body,
//!         &validators,
//!         Some(&CacheControl::public().max_age(60)),
//!         &headers,
//!     )
//! }
//! ```
//!
//! `If-None-Match` takes precedence over `If-Modified-Since`, as required by
//! RFC 9110. Entity tags are compared with the weak comparison function, so a
//! weak tag from the client matches a strong tag for the same opaque value.
//! The `If-None-Match: *` form matches every existing representation.
//!
//! These helpers do not set `Vary` or `Cache-Control` behind your back. Set
//! `Vary` for negotiated responses (for example `Accept-Encoding` on
//! compressed assets, or `Accept-Language` on localized pages), and use
//! [`CacheControl`] to describe who may reuse the response. Responses that
//! depend on a session, a user, or a CSRF token should normally be `private`,
//! `no-store`, or both.

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

/// The last second representable in an HTTP date (9999-12-31T23:59:59Z).
const MAX_HTTP_DATE_SECONDS: u64 = 253_402_300_799;

/// An HTTP entity tag used for `ETag` validators.
///
/// Prefer [`ETag::from_body`] for generated responses and
/// [`ETag::strong`]/[`ETag::weak`] for tags you derive yourself, such as a
/// database `updated_at` value. The opaque tag is rendered inside quotes;
/// characters outside the RFC 9110 `etagc` set are percent-encoded so the
/// header value is always valid.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ETag {
    opaque: String,
    weak: bool,
}

impl ETag {
    /// Create a strong entity tag from an opaque value.
    ///
    /// Surrounding whitespace, a leading `W/`, and a single pair of
    /// surrounding double quotes are removed before the tag is rendered.
    pub fn strong(opaque: impl AsRef<str>) -> Self {
        Self {
            opaque: normalize_opaque(opaque.as_ref()),
            weak: false,
        }
    }

    /// Create a weak entity tag from an opaque value.
    ///
    /// Weak tags are appropriate when two representations are semantically
    /// equivalent but not byte-identical, for example two renderings of the
    /// same page with different framing.
    pub fn weak(opaque: impl AsRef<str>) -> Self {
        Self {
            opaque: normalize_opaque(opaque.as_ref()),
            weak: true,
        }
    }

    /// Derive a strong entity tag from response bytes.
    ///
    /// The tag is the SHA-256 digest of the body, hex-encoded. The same bytes
    /// always produce the same tag, and different bytes produce different
    /// tags with overwhelming probability.
    pub fn from_body(body: impl AsRef<[u8]>) -> Self {
        let digest = Sha256::digest(body.as_ref());
        Self {
            opaque: hex_encode(&digest),
            weak: false,
        }
    }

    /// Return `true` when this is a weak entity tag.
    pub const fn is_weak(&self) -> bool {
        self.weak
    }

    /// Return the opaque tag without the `W/` prefix or quotes.
    pub fn opaque_tag(&self) -> &str {
        &self.opaque
    }

    /// Render the tag as an `ETag` header value.
    pub fn to_header_value(&self) -> HeaderValue {
        HeaderValue::from_str(&self.to_string()).expect("entity tags are ASCII")
    }
}

impl fmt::Display for ETag {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.weak {
            write!(formatter, "W/\"{}\"", self.opaque)
        } else {
            write!(formatter, "\"{}\"", self.opaque)
        }
    }
}

/// A `Last-Modified` timestamp for conditional requests.
///
/// The value is formatted with the HTTP-date grammar used by
/// `Last-Modified` and `If-Modified-Since`. Times before the Unix epoch are
/// clamped to the epoch and times after year 9999 are clamped to the last
/// representable second, so a bad timestamp cannot panic the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LastModified(SystemTime);

impl LastModified {
    /// Create a last-modified timestamp from a [`SystemTime`].
    pub const fn new(time: SystemTime) -> Self {
        Self(time)
    }

    /// Create a last-modified timestamp from Unix seconds.
    ///
    /// Returns `None` only if the timestamp cannot be represented as a
    /// [`SystemTime`].
    pub fn from_unix_seconds(seconds: u64) -> Option<Self> {
        UNIX_EPOCH
            .checked_add(Duration::from_secs(seconds))
            .map(Self)
    }

    /// Return the underlying [`SystemTime`].
    pub const fn system_time(self) -> SystemTime {
        self.0
    }

    /// Render the timestamp as a `Last-Modified` header value.
    pub fn to_header_value(&self) -> HeaderValue {
        HeaderValue::from_str(&self.to_string()).expect("HTTP dates are ASCII")
    }
}

impl From<SystemTime> for LastModified {
    fn from(time: SystemTime) -> Self {
        Self(time)
    }
}

impl From<OffsetDateTime> for LastModified {
    fn from(datetime: OffsetDateTime) -> Self {
        Self(SystemTime::from(datetime))
    }
}

impl fmt::Display for LastModified {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&format_http_date(self.0))
    }
}

/// The set of validators attached to a response.
///
/// Build a value with [`Validators::new`] or the [`From`] conversions for
/// [`ETag`] and [`LastModified`], then pass it to [`cacheable`] or
/// [`not_modified`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Validators {
    etag: Option<ETag>,
    last_modified: Option<LastModified>,
}

impl Validators {
    /// Create an empty validator set.
    pub const fn new() -> Self {
        Self {
            etag: None,
            last_modified: None,
        }
    }

    /// Attach an entity tag.
    pub fn with_etag(mut self, etag: ETag) -> Self {
        self.etag = Some(etag);
        self
    }

    /// Attach a last-modified timestamp.
    pub fn with_last_modified(mut self, last_modified: LastModified) -> Self {
        self.last_modified = Some(last_modified);
        self
    }

    /// Return the entity tag, when one is set.
    pub fn etag(&self) -> Option<&ETag> {
        self.etag.as_ref()
    }

    /// Return the last-modified timestamp, when one is set.
    pub const fn last_modified(&self) -> Option<LastModified> {
        self.last_modified
    }

    /// Return `true` when no validator is set.
    pub const fn is_empty(&self) -> bool {
        self.etag.is_none() && self.last_modified.is_none()
    }

    /// Evaluate the request's conditional headers against these validators.
    ///
    /// `If-None-Match` takes precedence over `If-Modified-Since`: when the
    /// request carries `If-None-Match`, the date header is ignored even if the
    /// tags do not match. Invalid tags and invalid dates are ignored rather
    /// than treated as errors.
    pub fn is_not_modified(&self, request_headers: &HeaderMap) -> bool {
        if request_headers.contains_key(header::IF_NONE_MATCH) {
            return self
                .etag
                .as_ref()
                .is_some_and(|etag| if_none_match_matches(request_headers, etag));
        }

        self.last_modified
            .is_some_and(|last_modified| if_modified_since_matches(request_headers, last_modified))
    }
}

impl From<ETag> for Validators {
    fn from(etag: ETag) -> Self {
        Self::new().with_etag(etag)
    }
}

impl From<LastModified> for Validators {
    fn from(last_modified: LastModified) -> Self {
        Self::new().with_last_modified(last_modified)
    }
}

/// Cache directives for a response, rendered as `Cache-Control`.
///
/// The builder covers the directives Lahak applications commonly need. Start
/// with [`CacheControl::public`] for shareable responses or
/// [`CacheControl::private`] for responses scoped to one user, then add ages
/// and the other directives as needed.
///
/// ```
/// use lahak_core::http::cache::CacheControl;
///
/// let policy = CacheControl::public()
///     .max_age(3600)
///     .stale_while_revalidate(60)
///     .must_revalidate();
/// assert_eq!(
///     policy.to_string(),
///     "public, max-age=3600, must-revalidate, stale-while-revalidate=60"
/// );
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheControl {
    visibility: Option<Visibility>,
    no_cache: bool,
    no_store: bool,
    max_age: Option<u64>,
    s_maxage: Option<u64>,
    must_revalidate: bool,
    immutable: bool,
    stale_while_revalidate: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Visibility {
    Public,
    Private,
}

impl CacheControl {
    /// Create an empty policy with no directives.
    pub const fn new() -> Self {
        Self {
            visibility: None,
            no_cache: false,
            no_store: false,
            max_age: None,
            s_maxage: None,
            must_revalidate: false,
            immutable: false,
            stale_while_revalidate: None,
        }
    }

    /// Create a policy that allows shared caches to store the response.
    pub const fn public() -> Self {
        Self {
            visibility: Some(Visibility::Public),
            ..Self::new()
        }
    }

    /// Create a policy that restricts storage to private caches.
    pub const fn private() -> Self {
        Self {
            visibility: Some(Visibility::Private),
            ..Self::new()
        }
    }

    /// Allow a cache to reuse the response for the given number of seconds.
    pub const fn max_age(mut self, seconds: u64) -> Self {
        self.max_age = Some(seconds);
        self
    }

    /// Like [`CacheControl::max_age`], but for shared caches.
    pub const fn s_maxage(mut self, seconds: u64) -> Self {
        self.s_maxage = Some(seconds);
        self
    }

    /// Require caches to revalidate the response before each reuse.
    pub const fn no_cache(mut self) -> Self {
        self.no_cache = true;
        self
    }

    /// Tell caches not to store the response at all.
    pub const fn no_store(mut self) -> Self {
        self.no_store = true;
        self
    }

    /// Require caches to revalidate stale responses.
    pub const fn must_revalidate(mut self) -> Self {
        self.must_revalidate = true;
        self
    }

    /// Mark the response body as unlikely to change while the URL is stable.
    pub const fn immutable(mut self) -> Self {
        self.immutable = true;
        self
    }

    /// Allow caches to serve a stale response while revalidating it in the
    /// background for the given number of seconds.
    pub const fn stale_while_revalidate(mut self, seconds: u64) -> Self {
        self.stale_while_revalidate = Some(seconds);
        self
    }

    /// Return `true` when no directive is set.
    pub const fn is_empty(&self) -> bool {
        self.visibility.is_none()
            && !self.no_cache
            && !self.no_store
            && self.max_age.is_none()
            && self.s_maxage.is_none()
            && !self.must_revalidate
            && !self.immutable
            && self.stale_while_revalidate.is_none()
    }

    /// Render the policy as a `Cache-Control` header value.
    ///
    /// Returns `None` for an empty policy, so callers do not emit an empty
    /// header.
    pub fn to_header_value(&self) -> Option<HeaderValue> {
        if self.is_empty() {
            return None;
        }
        HeaderValue::from_str(&self.to_string()).ok()
    }
}

impl fmt::Display for CacheControl {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut directives: Vec<String> = Vec::new();
        match self.visibility {
            Some(Visibility::Public) => directives.push("public".to_owned()),
            Some(Visibility::Private) => directives.push("private".to_owned()),
            None => {}
        }
        if self.no_cache {
            directives.push("no-cache".to_owned());
        }
        if self.no_store {
            directives.push("no-store".to_owned());
        }
        if let Some(seconds) = self.max_age {
            directives.push(format!("max-age={seconds}"));
        }
        if let Some(seconds) = self.s_maxage {
            directives.push(format!("s-maxage={seconds}"));
        }
        if self.must_revalidate {
            directives.push("must-revalidate".to_owned());
        }
        if self.immutable {
            directives.push("immutable".to_owned());
        }
        if let Some(seconds) = self.stale_while_revalidate {
            directives.push(format!("stale-while-revalidate={seconds}"));
        }
        formatter.write_str(&directives.join(", "))
    }
}

/// Build a response that answers conditional requests.
///
/// When the request's validators match, the result is an empty `304 Not
/// Modified` with the same `ETag`, `Last-Modified`, and `Cache-Control`
/// headers. Otherwise the result is a `200 OK` containing `body` and those
/// headers.
///
/// This helper is for safe methods (`GET` and `HEAD`). Do not use it to answer
/// `PUT`, `PATCH`, or `DELETE`: `If-None-Match` has different meaning for
/// unsafe methods (RFC 9110 §13.1.2).
///
/// The caller remains responsible for `Content-Type`, `Vary`, and any other
/// representation metadata. Add those headers after calling this function,
/// and only on the `200` branch when the header describes the body.
///
/// ```
/// use lahak_core::axum::http::{header, HeaderMap};
/// use lahak_core::http::cache::{cacheable, ETag};
///
/// let headers = HeaderMap::new();
/// let validators = ETag::from_body("hello").into();
/// let response = cacheable("hello", &validators, None, &headers);
/// assert!(response.status().is_success());
/// assert!(response.headers().contains_key(header::ETAG));
/// ```
pub fn cacheable(
    body: impl Into<Body>,
    validators: &Validators,
    cache_control: Option<&CacheControl>,
    request_headers: &HeaderMap,
) -> Response {
    let not_modified = validators.is_not_modified(request_headers);
    let mut response = Response::new(if not_modified {
        Body::empty()
    } else {
        body.into()
    });
    *response.status_mut() = if not_modified {
        StatusCode::NOT_MODIFIED
    } else {
        StatusCode::OK
    };
    insert_validator_headers(response.headers_mut(), validators);
    if let Some(policy) = cache_control.and_then(CacheControl::to_header_value) {
        response.headers_mut().insert(header::CACHE_CONTROL, policy);
    }
    response
}

/// Return a `304 Not Modified` response when the request's validators match.
///
/// This is the early-return form for handlers that want to short-circuit
/// before building a body. It is equivalent to the `304` branch of
/// [`cacheable`], without `Cache-Control`; add that header yourself if the
/// handler normally emits it.
pub fn not_modified(request_headers: &HeaderMap, validators: &Validators) -> Option<Response> {
    if !validators.is_not_modified(request_headers) {
        return None;
    }

    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::NOT_MODIFIED;
    insert_validator_headers(response.headers_mut(), validators);
    Some(response)
}

fn insert_validator_headers(headers: &mut HeaderMap, validators: &Validators) {
    if let Some(etag) = &validators.etag {
        headers.insert(header::ETAG, etag.to_header_value());
    }
    if let Some(last_modified) = validators.last_modified {
        headers.insert(header::LAST_MODIFIED, last_modified.to_header_value());
    }
}

fn if_none_match_matches(request_headers: &HeaderMap, etag: &ETag) -> bool {
    request_headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .any(|value| {
            value
                .to_str()
                .ok()
                .and_then(parse_if_none_match)
                .is_some_and(|condition| match condition {
                    IfNoneMatch::Any => true,
                    IfNoneMatch::Tags(tags) => tags.iter().any(|tag| tag == etag.opaque.as_bytes()),
                })
        })
}

fn if_modified_since_matches(request_headers: &HeaderMap, last_modified: LastModified) -> bool {
    request_headers
        .get(header::IF_MODIFIED_SINCE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| httpdate::parse_http_date(value).ok())
        .is_some_and(|since| last_modified.system_time() <= since)
}

enum IfNoneMatch {
    Any,
    Tags(Vec<Vec<u8>>),
}

fn parse_if_none_match(value: &str) -> Option<IfNoneMatch> {
    let bytes = value.as_bytes();
    let mut position = skip_optional_whitespace(bytes, 0);

    if bytes.get(position) == Some(&b'*') {
        let rest = skip_optional_whitespace(bytes, position + 1);
        return (rest == bytes.len()).then_some(IfNoneMatch::Any);
    }

    let mut tags = Vec::new();
    loop {
        position = skip_optional_whitespace(bytes, position);
        if bytes.get(position..position + 2) == Some(b"W/") {
            position += 2;
        }
        if bytes.get(position) != Some(&b'"') {
            return None;
        }
        position += 1;

        let mut tag = Vec::new();
        let mut closed = false;
        while let Some(&byte) = bytes.get(position) {
            match byte {
                b'\\' => {
                    position += 1;
                    tag.push(*bytes.get(position)?);
                    position += 1;
                }
                b'"' => {
                    closed = true;
                    position += 1;
                    break;
                }
                _ => {
                    tag.push(byte);
                    position += 1;
                }
            }
        }
        if !closed {
            return None;
        }
        tags.push(tag);

        position = skip_optional_whitespace(bytes, position);
        if position == bytes.len() {
            return Some(IfNoneMatch::Tags(tags));
        }
        if bytes.get(position) != Some(&b',') {
            return None;
        }
        position += 1;
    }
}

fn skip_optional_whitespace(bytes: &[u8], mut position: usize) -> usize {
    while matches!(bytes.get(position), Some(b' ' | b'\t')) {
        position += 1;
    }
    position
}

fn normalize_opaque(value: &str) -> String {
    let value = value.trim();
    let value = value.strip_prefix("W/").unwrap_or(value).trim();
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);

    let mut normalized = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        if (0x21..=0x7E).contains(&byte) && byte != b'"' && byte != b'\\' {
            normalized.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(normalized, "%{byte:02X}");
        }
    }
    normalized
}

fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(encoded, "{byte:02x}");
    }
    encoded
}

fn format_http_date(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
        .min(MAX_HTTP_DATE_SECONDS);
    httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::{cacheable, not_modified, CacheControl, ETag, LastModified, Validators};
    use axum::body::to_bytes;
    use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
    use std::time::{Duration, UNIX_EPOCH};

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.append(
                header::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn strong_etag_is_quoted() {
        assert_eq!(ETag::strong("v1").to_string(), "\"v1\"");
        assert_eq!(ETag::strong("\"v1\"").to_string(), "\"v1\"");
        assert_eq!(ETag::strong("W/\"v1\"").to_string(), "\"v1\"");
        assert!(!ETag::strong("v1").is_weak());
    }

    #[test]
    fn weak_etag_has_prefix() {
        assert_eq!(ETag::weak("v1").to_string(), "W/\"v1\"");
        assert!(ETag::weak("v1").is_weak());
    }

    #[test]
    fn opaque_tags_are_percent_encoded() {
        assert_eq!(ETag::strong("a b").to_string(), "\"a%20b\"");
        assert_eq!(ETag::strong("a\"b").to_string(), "\"a%22b\"");
        assert_eq!(ETag::strong("a\\b").to_string(), "\"a%5Cb\"");
    }

    #[test]
    fn body_etag_is_stable_and_distinct() {
        assert_eq!(ETag::from_body("hello"), ETag::from_body("hello"));
        assert_ne!(ETag::from_body("hello"), ETag::from_body("hello!"));
        assert_eq!(ETag::from_body("hello").opaque_tag().len(), 64);
    }

    #[test]
    fn last_modified_formats_http_date() {
        let time = UNIX_EPOCH + Duration::from_secs(1_766_000_000);
        let last_modified = LastModified::new(time);
        assert_eq!(
            last_modified.to_string(),
            httpdate::fmt_http_date(time).to_string()
        );
        assert_eq!(
            LastModified::from(UNIX_EPOCH + Duration::from_secs(0)).to_string(),
            "Thu, 01 Jan 1970 00:00:00 GMT"
        );
    }

    #[test]
    fn last_modified_before_epoch_and_after_year_9999_do_not_panic() {
        let before = LastModified::new(UNIX_EPOCH - Duration::from_secs(60));
        assert_eq!(before.to_string(), "Thu, 01 Jan 1970 00:00:00 GMT");
        let after = LastModified::new(UNIX_EPOCH + Duration::from_secs(u64::MAX / 2));
        assert!(after.to_string().ends_with("GMT"));
    }

    #[test]
    fn cache_control_renders_directives_in_order() {
        let policy = CacheControl::public()
            .max_age(3600)
            .s_maxage(60)
            .must_revalidate()
            .stale_while_revalidate(30);
        assert_eq!(
            policy.to_string(),
            "public, max-age=3600, s-maxage=60, must-revalidate, stale-while-revalidate=30"
        );

        let policy = CacheControl::private().no_cache().no_store().immutable();
        assert_eq!(policy.to_string(), "private, no-cache, no-store, immutable");
    }

    #[test]
    fn empty_cache_control_has_no_header_value() {
        assert!(CacheControl::new().is_empty());
        assert!(CacheControl::new().to_header_value().is_none());
    }

    #[test]
    fn if_none_match_matches_exact_and_weak_tags() {
        let validators = Validators::from(ETag::strong("v1"));

        assert!(validators.is_not_modified(&headers(&[("if-none-match", "\"v1\"")])));
        assert!(validators.is_not_modified(&headers(&[("if-none-match", "W/\"v1\"")])));
        assert!(validators.is_not_modified(&headers(&[("if-none-match", "\"other\", \"v1\"")])));
        assert!(validators.is_not_modified(&headers(&[("if-none-match", "*")])));
        assert!(!validators.is_not_modified(&headers(&[("if-none-match", "\"other\"")])));
    }

    #[test]
    fn weak_validator_matches_strong_client_tag() {
        let validators = Validators::from(ETag::weak("v1"));
        assert!(validators.is_not_modified(&headers(&[("if-none-match", "\"v1\"")])));
    }

    #[test]
    fn malformed_if_none_match_is_ignored() {
        let validators = Validators::from(ETag::strong("v1"));
        assert!(!validators.is_not_modified(&headers(&[("if-none-match", "not-a-tag")])));
        assert!(!validators.is_not_modified(&headers(&[("if-none-match", "\"v1")])));
    }

    #[test]
    fn if_modified_since_matches_equal_and_newer_dates() {
        let time = UNIX_EPOCH + Duration::from_secs(1_766_000_000);
        let validators = Validators::from(LastModified::new(time));
        let formatted = httpdate::fmt_http_date(time).to_string();

        assert!(validators.is_not_modified(&headers(&[("if-modified-since", &formatted)])));
        let later = httpdate::fmt_http_date(time + Duration::from_secs(60)).to_string();
        assert!(validators.is_not_modified(&headers(&[("if-modified-since", &later)])));

        let earlier = httpdate::fmt_http_date(time - Duration::from_secs(60)).to_string();
        assert!(!validators.is_not_modified(&headers(&[("if-modified-since", &earlier)])));
        assert!(!validators.is_not_modified(&headers(&[("if-modified-since", "not a date")])));
    }

    #[test]
    fn if_none_match_takes_precedence_over_if_modified_since() {
        let time = UNIX_EPOCH + Duration::from_secs(1_766_000_000);
        let validators = Validators::new()
            .with_etag(ETag::strong("v1"))
            .with_last_modified(LastModified::new(time));
        let formatted = httpdate::fmt_http_date(time + Duration::from_secs(60)).to_string();

        assert!(!validators.is_not_modified(&headers(&[
            ("if-none-match", "\"other\""),
            ("if-modified-since", &formatted),
        ])));
        assert!(validators.is_not_modified(&headers(&[
            ("if-none-match", "\"v1\""),
            ("if-modified-since", "not a date"),
        ])));
    }

    #[test]
    fn if_modified_since_is_ignored_when_if_none_match_is_present_without_etag() {
        let time = UNIX_EPOCH + Duration::from_secs(1_766_000_000);
        let validators = Validators::from(LastModified::new(time));
        let formatted = httpdate::fmt_http_date(time + Duration::from_secs(60)).to_string();

        assert!(!validators.is_not_modified(&headers(&[
            ("if-none-match", "\"anything\""),
            ("if-modified-since", &formatted),
        ])));
    }

    #[test]
    fn empty_validators_never_match() {
        let validators = Validators::new();
        assert!(validators.is_empty());
        assert!(!validators.is_not_modified(&headers(&[("if-none-match", "*")])));
        assert!(!validators.is_not_modified(&headers(&[(
            "if-modified-since",
            "Thu, 01 Jan 1970 00:00:00 GMT"
        )])));
    }

    #[tokio::test]
    async fn cacheable_returns_200_with_headers() {
        let validators = Validators::from(ETag::strong("v1"));
        let response = cacheable(
            "hello",
            &validators,
            Some(&CacheControl::public().max_age(60)),
            &HeaderMap::new(),
        );

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get(header::ETAG).unwrap(), "\"v1\"");
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL).unwrap(),
            "public, max-age=60"
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(&body[..], b"hello");
    }

    #[tokio::test]
    async fn cacheable_returns_304_without_body() {
        let validators = Validators::from(ETag::strong("v1"));
        let response = cacheable(
            "hello",
            &validators,
            Some(&CacheControl::private().no_cache()),
            &headers(&[("if-none-match", "\"v1\"")]),
        );

        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(response.headers().get(header::ETAG).unwrap(), "\"v1\"");
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL).unwrap(),
            "private, no-cache"
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(body.is_empty());
    }

    #[test]
    fn not_modified_returns_none_or_304() {
        let validators = Validators::from(ETag::strong("v1"));
        assert!(not_modified(&HeaderMap::new(), &validators).is_none());

        let response = not_modified(&headers(&[("if-none-match", "*")]), &validators)
            .expect("matching request");
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(response.headers().get(header::ETAG).unwrap(), "\"v1\"");
    }
}
