//! Named routes and URL reversing.
//!
//! Axum does not expose named routes or route introspection: a `Router` only
//! stores its path patterns privately. Lahak therefore records a small,
//! optional name-to-pattern manifest alongside the router. Dispatch is still
//! performed entirely by Axum; the manifest is only consulted when building a
//! URL.
//!
//! Apps may register named routes, unnamed routes, or both. A route that has
//! no manifest entry still works normally and simply cannot be reversed.
//!
//! ```
//! use lahak_core::urls::{RouteManifest, UrlArgs, UrlRegistry};
//!
//! let mut routes = UrlRegistry::default();
//! routes.insert("blog:post_detail", "/blog/posts/{post_id}").unwrap();
//! let url = routes
//!     .reverse("blog:post_detail", UrlArgs::new().insert("post_id", 42))
//!     .unwrap();
//! assert_eq!(url.as_str(), "/blog/posts/42");
//! ```

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;

use axum::routing::MethodRouter;
use axum::Router;
use thiserror::Error;

use crate::app::AppRegistration;
use crate::extractors::TemplateMeta;
use crate::http::redirect::encode_query_value;
use crate::state::AppState;

/// A single name-to-path entry in a [`RouteManifest`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedRoute {
    name: String,
    path: String,
}

impl NamedRoute {
    /// Create a named route.
    ///
    /// `path` uses Axum's path syntax, for example `/posts/{post_id}` or
    /// `/files/{*path}`.
    pub fn new(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            path: path.into(),
        }
    }

    /// The route's local name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The route's path pattern.
    pub fn path(&self) -> &str {
        &self.path
    }
}

/// An optional collection of route declarations contributed by an app.
///
/// The manifest is independent of the Axum router. It records named routes for
/// URL reversing and unnamed routes for introspection (such as the
/// `show-routes` command). Apps that do not want either can leave it empty,
/// and routes owned by opaque third-party routers can still be listed by the
/// host through an explicit manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RouteManifest {
    routes: Vec<NamedRoute>,
    unnamed: Vec<String>,
}

impl RouteManifest {
    /// Create an empty manifest.
    pub const fn new() -> Self {
        Self {
            routes: Vec::new(),
            unnamed: Vec::new(),
        }
    }

    /// Add a named route.
    pub fn route(mut self, name: impl Into<String>, path: impl Into<String>) -> Self {
        self.routes.push(NamedRoute::new(name, path));
        self
    }

    /// Add a route without a name.
    ///
    /// Unnamed routes cannot be reversed, but they are included when routes are
    /// listed. Use this for routes added to a plain [`Router`] that Lahak cannot
    /// introspect.
    pub fn unnamed(mut self, path: impl Into<String>) -> Self {
        self.unnamed.push(path.into());
        self
    }

    /// Name an opaque mount point.
    ///
    /// This adds two routes:
    ///
    /// - `name` for the mount root;
    /// - `{name}_path` for the remainder of the mounted tree, using `{*path}`.
    ///
    /// The second entry is useful for third-party routers that do not expose
    /// their own route names.
    pub fn mount(self, name: impl Into<String>, prefix: impl Into<String>) -> Self {
        let name = name.into();
        let prefix = prefix.into();
        let rest_name = format!("{name}_path");
        let rest_path = format!("{}/{{*path}}", prefix.trim_end_matches('/'));
        self.route(name, prefix).route(rest_name, rest_path)
    }

    /// Append another manifest.
    pub fn merge(mut self, other: Self) -> Self {
        self.routes.extend(other.routes);
        self.unnamed.extend(other.unnamed);
        self
    }

    /// Add one route in place.
    pub fn push(&mut self, route: NamedRoute) {
        self.routes.push(route);
    }

    /// Add one unnamed route in place.
    pub fn push_unnamed(&mut self, path: impl Into<String>) {
        self.unnamed.push(path.into());
    }

    /// Return the named routes in registration order.
    pub fn routes(&self) -> &[NamedRoute] {
        &self.routes
    }

    /// Return the unnamed routes in registration order.
    pub fn unnamed_routes(&self) -> &[String] {
        &self.unnamed
    }

    /// Return whether the manifest is empty.
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty() && self.unnamed.is_empty()
    }
}

/// Named arguments for a reverse lookup.
///
/// Use [`url_args!`](crate::url_args) to build this in application code and
/// templates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlArgs {
    values: Vec<(Cow<'static, str>, String)>,
}

impl UrlArgs {
    /// Create an empty argument set.
    pub const fn new() -> Self {
        Self { values: Vec::new() }
    }

    /// Add or replace an argument.
    pub fn insert(mut self, key: impl Into<Cow<'static, str>>, value: impl ToString) -> Self {
        let key = key.into();
        let value = value.to_string();
        if let Some(existing) = self
            .values
            .iter_mut()
            .find(|(existing, _)| existing == &key)
        {
            existing.1 = value;
        } else {
            self.values.push((key, value));
        }
        self
    }

    /// Return one argument's value.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, value)| value.as_str())
    }

    /// Iterate over the arguments.
    pub fn iter(&self) -> impl Iterator<Item = (&Cow<'static, str>, &String)> {
        self.values.iter().map(|(key, value)| (key, value))
    }

    /// Return whether there are no arguments.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Build [`UrlArgs`] from `key => value` pairs.
///
/// ```
/// use lahak_core::url_args;
///
/// let args = url_args!("post_id" => 42, "slug" => "hello");
/// assert_eq!(args.get("post_id"), Some("42"));
/// ```
#[macro_export]
macro_rules! url_args {
    ( $($key:expr => $value:expr),* $(,)? ) => {{
        let mut args = $crate::urls::UrlArgs::new();
        $(
            args = args.insert($key, $value);
        )*
        args
    }};
}

// Allow `urls::args!(...)` in Askama templates with only `use ...::urls;`.
pub use crate::url_args as args;

/// A generated, percent-encoded URL path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Url(String);

impl Url {
    /// Return the URL as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consume the URL and return its string.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for Url {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for Url {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for Url {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Errors produced while validating or reversing a route.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ReverseError {
    /// No route with this name was registered.
    #[error("unknown route `{0}`")]
    UnknownRoute(String),
    /// The route requires a path parameter that was not supplied.
    #[error("route `{route}` requires parameter `{param}`")]
    MissingParameter {
        /// Route being reversed.
        route: String,
        /// Missing parameter name.
        param: String,
    },
    /// An argument was supplied that the route does not use.
    #[error("route `{route}` does not take parameter `{param}`")]
    UnexpectedParameter {
        /// Route being reversed.
        route: String,
        /// Unexpected parameter name.
        param: String,
    },
    /// The same route name was registered more than once.
    #[error("duplicate route name `{0}`")]
    DuplicateRoute(String),
    /// A route name contains unsupported characters.
    #[error("invalid route name `{name}`: {reason}")]
    InvalidName {
        /// Invalid route name.
        name: String,
        /// Reason the name is invalid.
        reason: String,
    },
    /// A route pattern could not be parsed.
    #[error("invalid route path `{path}`: {reason}")]
    InvalidPath {
        /// Invalid route path.
        path: String,
        /// Reason the path is invalid.
        reason: String,
    },
    /// A language-specific URL was requested while URL prefixes are disabled.
    #[error("language-specific URLs are disabled; set i18n.language_prefix")]
    LanguageUrlsDisabled,
    /// A language-specific URL was requested for an unconfigured language.
    #[error("unsupported language `{0}`")]
    UnsupportedLanguage(String),
}

/// Validate a local route name (the part after the app namespace).
pub fn validate_route_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("route name must not be empty".to_owned());
    }
    if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "-_.".contains(character))
    {
        return Err(
            "route name may contain only ASCII letters, digits, hyphens, underscores, and dots"
                .to_owned(),
        );
    }
    Ok(())
}

fn validate_registry_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("route name must not be empty".to_owned());
    }
    if !name
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "-_.:".contains(character))
    {
        return Err(
            "route name may contain only ASCII letters, digits, hyphens, underscores, dots, and namespace separators"
                .to_owned(),
        );
    }
    if name.starts_with(':') || name.ends_with(':') || name.contains("::") {
        return Err("route name namespace separator must sit between non-empty parts".to_owned());
    }
    Ok(())
}

/// Validate an Axum path pattern for use with reverse routing.
pub fn validate_route_path(path: &str) -> Result<(), String> {
    RoutePattern::parse("<route>", path)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[derive(Clone, Debug)]
struct RoutePattern {
    name: String,
    segments: Vec<Segment>,
}

#[derive(Clone, Debug)]
enum Segment {
    Static(String),
    Param(String),
    Wildcard(String),
}

fn is_parameter_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

impl RoutePattern {
    fn parse(name: &str, path: &str) -> Result<Self, ReverseError> {
        if !path.starts_with('/') {
            return Err(ReverseError::InvalidPath {
                path: path.to_owned(),
                reason: "path must start with `/`".to_owned(),
            });
        }
        if path.contains(['?', '#']) {
            return Err(ReverseError::InvalidPath {
                path: path.to_owned(),
                reason: "path must not contain a query string or fragment".to_owned(),
            });
        }

        let mut segments = Vec::new();
        let mut parameters = HashSet::new();
        let body = &path[1..];
        for part in body.split('/') {
            if part.is_empty() {
                segments.push(Segment::Static(String::new()));
                continue;
            }

            if part.starts_with("{{") || part.ends_with("}}") {
                // matchit escapes literal braces by doubling them.
                let unescaped = part.replace("{{", "{").replace("}}", "}");
                segments.push(Segment::Static(unescaped));
                continue;
            }

            if part.starts_with('{') && part.ends_with('}') && part.len() >= 2 {
                let inner = &part[1..part.len() - 1];
                if let Some(parameter) = inner.strip_prefix('*') {
                    if !is_parameter_name(parameter) {
                        return Err(ReverseError::InvalidPath {
                            path: path.to_owned(),
                            reason: format!("invalid wildcard `{parameter}`"),
                        });
                    }
                    if !parameters.insert(parameter.to_owned()) {
                        return Err(ReverseError::InvalidPath {
                            path: path.to_owned(),
                            reason: format!("duplicate parameter `{parameter}`"),
                        });
                    }
                    segments.push(Segment::Wildcard(parameter.to_owned()));
                } else {
                    if !is_parameter_name(inner) {
                        return Err(ReverseError::InvalidPath {
                            path: path.to_owned(),
                            reason: format!("invalid parameter `{inner}`"),
                        });
                    }
                    if !parameters.insert(inner.to_owned()) {
                        return Err(ReverseError::InvalidPath {
                            path: path.to_owned(),
                            reason: format!("duplicate parameter `{inner}`"),
                        });
                    }
                    segments.push(Segment::Param(inner.to_owned()));
                }
                continue;
            }

            if part.contains('{') || part.contains('}') {
                // matchit escapes literal braces by doubling them.
                let unescaped = part.replace("{{", "{").replace("}}", "}");
                if unescaped.contains('{') || unescaped.contains('}') {
                    return Err(ReverseError::InvalidPath {
                        path: path.to_owned(),
                        reason: "unbalanced braces in static segment".to_owned(),
                    });
                }
                segments.push(Segment::Static(unescaped));
                continue;
            }

            segments.push(Segment::Static(part.to_owned()));
        }

        for (index, segment) in segments.iter().enumerate() {
            if matches!(segment, Segment::Wildcard(_)) && index + 1 != segments.len() {
                return Err(ReverseError::InvalidPath {
                    path: path.to_owned(),
                    reason: "wildcard must be the final path segment".to_owned(),
                });
            }
        }

        Ok(Self {
            name: name.to_owned(),
            segments,
        })
    }

    fn reverse(&self, args: &UrlArgs) -> Result<Url, ReverseError> {
        let mut used = HashSet::new();
        let mut rendered = String::new();

        for (index, segment) in self.segments.iter().enumerate() {
            if index > 0 {
                rendered.push('/');
            }
            match segment {
                Segment::Static(value) => rendered.push_str(value),
                Segment::Param(parameter) => {
                    let value =
                        args.get(parameter)
                            .ok_or_else(|| ReverseError::MissingParameter {
                                route: self.name.clone(),
                                param: parameter.clone(),
                            })?;
                    used.insert(parameter.as_str());
                    rendered.push_str(&encode_path_segment(value));
                }
                Segment::Wildcard(parameter) => {
                    let value =
                        args.get(parameter)
                            .ok_or_else(|| ReverseError::MissingParameter {
                                route: self.name.clone(),
                                param: parameter.clone(),
                            })?;
                    used.insert(parameter.as_str());
                    let encoded = value
                        .split('/')
                        .map(encode_path_segment)
                        .collect::<Vec<_>>()
                        .join("/");
                    rendered.push_str(&encoded);
                }
            }
        }

        if !rendered.starts_with('/') {
            rendered.insert(0, '/');
        }

        for (key, _) in args.iter() {
            if !used.contains(key.as_ref()) {
                return Err(ReverseError::UnexpectedParameter {
                    route: self.name.clone(),
                    param: key.to_string(),
                });
            }
        }

        Ok(Url(rendered))
    }
}

/// A collection of named route patterns.
#[derive(Clone, Debug, Default)]
pub struct UrlRegistry {
    routes: HashMap<String, RoutePattern>,
}

impl UrlRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            routes: HashMap::new(),
        }
    }

    /// Register one route.
    pub fn insert(
        &mut self,
        name: impl Into<String>,
        path: impl Into<String>,
    ) -> Result<(), ReverseError> {
        let name = name.into();
        validate_registry_name(&name).map_err(|reason| ReverseError::InvalidName {
            name: name.clone(),
            reason,
        })?;
        let path = path.into();
        let pattern = RoutePattern::parse(&name, &path)?;
        if self.routes.insert(name.clone(), pattern).is_some() {
            return Err(ReverseError::DuplicateRoute(name));
        }
        Ok(())
    }

    /// Register every route in a manifest under `namespace`.
    pub fn insert_manifest(
        &mut self,
        namespace: &str,
        manifest: &RouteManifest,
    ) -> Result<(), ReverseError> {
        for route in manifest.routes() {
            self.insert(
                format!("{namespace}:{}", route.name()),
                route.path().to_owned(),
            )?;
        }
        Ok(())
    }

    /// Register a manifest below a mount prefix.
    ///
    /// The manifest's route paths are resolved relative to `prefix`. This is
    /// used for the admin site, whose route table is expressed relative to the
    /// configured admin URL.
    pub fn insert_manifest_at(
        &mut self,
        namespace: &str,
        prefix: &str,
        manifest: &RouteManifest,
    ) -> Result<(), ReverseError> {
        for route in manifest.routes() {
            let path = if route.path().is_empty() {
                prefix.to_owned()
            } else {
                join_root(prefix, route.path())
            };
            self.insert(format!("{namespace}:{}", route.name()), path)?;
        }
        Ok(())
    }

    /// Build a registry from app manifests.
    ///
    /// Names are namespaced with the app's stable ID and paths are prefixed
    /// with the app's URL root.
    pub fn from_registrations(registrations: &[AppRegistration]) -> Result<Self, ReverseError> {
        let mut registry = Self::new();
        for app in registrations {
            for route in app.url_routes().routes() {
                validate_route_name(route.name()).map_err(|reason| ReverseError::InvalidName {
                    name: format!("{}:{}", app.id(), route.name()),
                    reason,
                })?;
                registry.insert(
                    format!("{}:{}", app.id(), route.name()),
                    join_root(app.url_root(), route.path()),
                )?;
            }
        }
        Ok(registry)
    }

    /// Reverse a named route.
    pub fn reverse(&self, name: &str, args: UrlArgs) -> Result<Url, ReverseError> {
        self.reverse_with_prefix(name, args, None)
    }

    /// Reverse a named route inside a language prefix.
    ///
    /// Framework-owned `admin:` and `i18n:` routes are not prefixed.
    pub fn reverse_with_prefix(
        &self,
        name: &str,
        args: UrlArgs,
        prefix: Option<&str>,
    ) -> Result<Url, ReverseError> {
        let pattern = self
            .routes
            .get(name)
            .ok_or_else(|| ReverseError::UnknownRoute(name.to_owned()))?;
        let url = pattern.reverse(&args)?;
        if prefix.is_some() && is_localized_route(name) {
            Ok(Url(apply_language_prefix(&url.0, prefix)))
        } else {
            Ok(url)
        }
    }

    /// Reverse a named route and append query parameters.
    pub fn reverse_with_query(
        &self,
        name: &str,
        args: UrlArgs,
        query: UrlArgs,
    ) -> Result<Url, ReverseError> {
        self.reverse_with_query_and_prefix(name, args, query, None)
    }

    /// Reverse a named route inside a language prefix and append query
    /// parameters.
    pub fn reverse_with_query_and_prefix(
        &self,
        name: &str,
        args: UrlArgs,
        query: UrlArgs,
        prefix: Option<&str>,
    ) -> Result<Url, ReverseError> {
        let mut url = self.reverse_with_prefix(name, args, prefix)?.into_string();
        if !query.is_empty() {
            url.push('?');
            let encoded = query
                .iter()
                .map(|(key, value)| {
                    format!("{}={}", encode_query_value(key), encode_query_value(value))
                })
                .collect::<Vec<_>>()
                .join("&");
            url.push_str(&encoded);
        }
        Ok(Url(url))
    }

    /// Return whether a route name is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.routes.contains_key(name)
    }

    /// Return the number of registered routes.
    pub fn len(&self) -> usize {
        self.routes.len()
    }

    /// Return whether the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }
}

fn encode_path_segment(value: &str) -> String {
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

/// Join an app URL root and a local route path.
///
/// ```
/// use lahak_core::urls::join_root;
///
/// assert_eq!(join_root("", "/posts"), "/posts");
/// assert_eq!(join_root("/blog", "/posts/{id}"), "/blog/posts/{id}");
/// assert_eq!(join_root("/blog/", "/"), "/blog/");
/// assert_eq!(join_root("/blog", ""), "/blog");
/// ```
pub fn join_root(root: &str, path: &str) -> String {
    let root = root.trim_end_matches('/');
    if path.is_empty() {
        return if root.is_empty() {
            "/".to_owned()
        } else {
            root.to_owned()
        };
    }
    if path == "/" {
        return if root.is_empty() {
            "/".to_owned()
        } else {
            format!("{root}/")
        };
    }
    let path = path.trim_start_matches('/');
    if root.is_empty() {
        format!("/{path}")
    } else {
        format!("{root}/{path}")
    }
}

/// Prefix a root-relative path with a language segment.
pub(crate) fn apply_language_prefix(path: &str, prefix: Option<&str>) -> String {
    let Some(prefix) = prefix.filter(|prefix| !prefix.is_empty()) else {
        return path.to_owned();
    };
    if !path.starts_with('/') {
        return path.to_owned();
    }
    if path == "/" {
        format!("/{prefix}")
    } else if let Some(query) = path.strip_prefix("/?") {
        format!("/{prefix}?{query}")
    } else {
        format!("/{prefix}{path}")
    }
}

/// Return whether a named route belongs to a localized app surface.
///
/// Framework-owned `admin:` and `i18n:` routes are never prefixed.
pub fn is_localized_route(name: &str) -> bool {
    !name.starts_with("admin:") && !name.starts_with("i18n:")
}

/// An Axum router that also records named routes.
///
/// This is optional sugar. Apps can keep using a plain [`Router`] and attach a
/// [`RouteManifest`] separately, or mix named and unnamed routes through
/// [`NamedRouteExt`].
pub struct NamedRouter<S = AppState> {
    router: Router<S>,
    manifest: RouteManifest,
}

/// The named router type used by [`AppRegistration`].
pub type AppRouter = NamedRouter<AppState>;

impl<S> NamedRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    /// Create an empty named router.
    pub fn new() -> Self {
        Self {
            router: Router::new(),
            manifest: RouteManifest::new(),
        }
    }

    /// Register a named route.
    pub fn route(
        mut self,
        name: impl Into<String>,
        path: &str,
        method_router: MethodRouter<S>,
    ) -> Self {
        self.manifest = self.manifest.route(name, path);
        self.router = self.router.route(path, method_router);
        self
    }

    /// Register a route without a name.
    ///
    /// The path is recorded in the manifest for route introspection even though
    /// it cannot be reversed.
    pub fn route_unnamed(mut self, path: &str, method_router: MethodRouter<S>) -> Self {
        self.manifest.push_unnamed(path);
        self.router = self.router.route(path, method_router);
        self
    }

    /// Merge a plain, unnamed router.
    ///
    /// Axum does not expose the routes owned by an opaque router, so paths
    /// merged this way are not recorded for inspection.
    pub fn merge_unnamed(mut self, router: Router<S>) -> Self {
        self.router = self.router.merge(router);
        self
    }

    /// Merge another named router.
    pub fn merge_named(mut self, other: Self) -> Self {
        self.router = self.router.merge(other.router);
        self.manifest = self.manifest.merge(other.manifest);
        self
    }

    /// Transform the underlying Axum router while keeping the manifest.
    pub fn map_router(mut self, map: impl FnOnce(Router<S>) -> Router<S>) -> Self {
        self.router = map(self.router);
        self
    }

    /// Borrow the underlying router.
    pub fn router(&self) -> &Router<S> {
        &self.router
    }

    /// Borrow the recorded manifest.
    pub fn manifest(&self) -> &RouteManifest {
        &self.manifest
    }

    /// Split into a plain Axum router and its manifest.
    pub fn into_parts(self) -> (Router<S>, RouteManifest) {
        (self.router, self.manifest)
    }
}

impl<S> Default for NamedRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    fn default() -> Self {
        Self::new()
    }
}

/// Record a named route while keeping a plain Axum [`Router`].
///
/// This is the lowest-friction way to mix named and unnamed routes without
/// changing the router type:
///
/// ```rust,ignore
/// let mut manifest = RouteManifest::new();
/// let router = Router::new()
///     .route("/health", get(health))
///     .named_route(&mut manifest, "post_list", "/posts", get(list))
///     .layer(tower_http::trace::TraceLayer::new_for_http());
/// ```
pub trait NamedRouteExt<S>: Sized {
    /// Register a route and append its name to `manifest`.
    fn named_route(
        self,
        manifest: &mut RouteManifest,
        name: impl Into<String>,
        path: &str,
        method_router: MethodRouter<S>,
    ) -> Self;
}

impl<S> NamedRouteExt<S> for Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    fn named_route(
        self,
        manifest: &mut RouteManifest,
        name: impl Into<String>,
        path: &str,
        method_router: MethodRouter<S>,
    ) -> Self {
        manifest.push(NamedRoute::new(name, path));
        self.route(path, method_router)
    }
}

/// Reverse a route in an Askama template.
///
/// ```html
/// <a href="{{ "blog:post_detail" | urls::url(urls::args!("post_id" => post.id)) }}">
/// ```
///
/// The template's `meta` value is supplied by `TemplateResponse`. A missing
/// route or argument fails rendering instead of producing a broken link.
#[allow(missing_docs)]
mod filter {
    use super::*;

    #[askama::filter_fn]
    pub fn url(
        name: impl fmt::Display,
        values: &dyn askama::Values,
        #[optional(UrlArgs::new())] args: UrlArgs,
    ) -> askama::Result<String> {
        let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
        meta.reverse(&name.to_string(), args)
            .map(Url::into_string)
            .map_err(askama::Error::custom)
    }

    #[askama::filter_fn]
    pub fn url_for(
        name: impl fmt::Display,
        values: &dyn askama::Values,
        language: &str,
        #[optional(UrlArgs::new())] args: UrlArgs,
    ) -> askama::Result<String> {
        let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
        meta.reverse_for_language(language, &name.to_string(), args)
            .map(Url::into_string)
            .map_err(askama::Error::custom)
    }
}

pub use filter::{url, url_for};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use askama::Template;

    use super::{
        join_root, validate_route_name, validate_route_path, AppRouter, ReverseError,
        RouteManifest, UrlArgs, UrlRegistry,
    };
    use crate::configuration::settings::{I18nSettings, LanguagePrefixMode};
    use crate::extractors::test_meta;
    use crate::i18n::LanguageUrlCatalog;
    use crate::urls;
    use axum::routing::get;
    use fluent_templates::LanguageIdentifier;

    #[derive(Template)]
    #[template(
        source = r#"<a href="{{ "blog:post_detail" | urls::url(urls::args!("post_id" => 7)) }}">post</a>"#,
        ext = "html"
    )]
    struct LinkTemplate {
        meta: crate::extractors::TemplateMeta,
    }

    #[derive(Template)]
    #[template(
        source = r#"<a href="{{ "blog:post_list" | urls::url_for("he") }}">posts</a>"#,
        ext = "html"
    )]
    struct LanguageLinkTemplate {
        meta: crate::extractors::TemplateMeta,
    }

    #[derive(Template)]
    #[template(
        source = r#"<a href="{{ "blog:post_detail" | urls::url_for("he", urls::args!("post_id" => 7)) }}">post</a>"#,
        ext = "html"
    )]
    struct LanguageLinkWithArgsTemplate {
        meta: crate::extractors::TemplateMeta,
    }

    #[derive(Template)]
    #[template(
        source = r#"<a href="{{ "blog:post_list" | urls::url_for("en-US") }}">posts</a>"#,
        ext = "html"
    )]
    struct DefaultLanguageLinkTemplate {
        meta: crate::extractors::TemplateMeta,
    }

    #[derive(Template)]
    #[template(
        source = r#"<a href="{{ "blog:missing" | urls::url }}">missing</a>"#,
        ext = "html"
    )]
    struct MissingLinkTemplate {
        meta: crate::extractors::TemplateMeta,
    }

    fn registry() -> UrlRegistry {
        let mut registry = UrlRegistry::new();
        registry
            .insert("blog:post_list", "/blog/posts")
            .expect("valid route");
        registry
            .insert("blog:post_detail", "/blog/posts/{post_id}")
            .expect("valid route");
        registry
            .insert("blog:files", "/blog/files/{*path}")
            .expect("valid route");
        registry
    }

    fn language_catalog(mode: LanguagePrefixMode) -> Arc<LanguageUrlCatalog> {
        let languages = ["en-US", "he"]
            .into_iter()
            .map(|language| {
                (
                    language.to_owned(),
                    language.parse::<LanguageIdentifier>().unwrap(),
                )
            })
            .collect::<Vec<_>>();
        let settings = I18nSettings {
            language_prefix: mode,
            ..I18nSettings::default()
        };
        Arc::new(LanguageUrlCatalog::new(&settings, &languages).unwrap())
    }

    #[test]
    fn root_join_handles_empty_and_trailing_slashes() {
        assert_eq!(join_root("", "/posts"), "/posts");
        assert_eq!(join_root("/blog", "/posts/{id}"), "/blog/posts/{id}");
        assert_eq!(join_root("/blog/", "/posts"), "/blog/posts");
        assert_eq!(join_root("/blog", "/"), "/blog/");
        assert_eq!(join_root("/blog/", ""), "/blog");
        assert_eq!(join_root("", ""), "/");
        assert_eq!(join_root("/", "/posts"), "/posts");
    }

    #[test]
    fn simple_routes_reverse() {
        let registry = registry();
        assert_eq!(
            registry
                .reverse("blog:post_list", UrlArgs::new())
                .unwrap()
                .as_str(),
            "/blog/posts"
        );
        assert_eq!(
            registry
                .reverse("blog:post_detail", UrlArgs::new().insert("post_id", 42))
                .unwrap()
                .as_str(),
            "/blog/posts/42"
        );
    }

    #[test]
    fn parameters_are_percent_encoded() {
        let registry = registry();
        assert_eq!(
            registry
                .reverse(
                    "blog:post_detail",
                    UrlArgs::new().insert("post_id", "a/b c?d#e"),
                )
                .unwrap()
                .as_str(),
            "/blog/posts/a%2Fb%20c%3Fd%23e"
        );
    }

    #[test]
    fn wildcards_preserve_separators() {
        let registry = registry();
        assert_eq!(
            registry
                .reverse("blog:files", UrlArgs::new().insert("path", "css/app.css"))
                .unwrap()
                .as_str(),
            "/blog/files/css/app.css"
        );
        assert_eq!(
            registry
                .reverse("blog:files", UrlArgs::new().insert("path", "a b/c"))
                .unwrap()
                .as_str(),
            "/blog/files/a%20b/c"
        );
    }

    #[test]
    fn missing_and_unexpected_parameters_are_errors() {
        let registry = registry();
        assert_eq!(
            registry.reverse("blog:post_detail", UrlArgs::new()),
            Err(ReverseError::MissingParameter {
                route: "blog:post_detail".to_owned(),
                param: "post_id".to_owned(),
            })
        );
        assert_eq!(
            registry.reverse("blog:post_list", UrlArgs::new().insert("unused", "value")),
            Err(ReverseError::UnexpectedParameter {
                route: "blog:post_list".to_owned(),
                param: "unused".to_owned(),
            })
        );
        assert_eq!(
            registry.reverse("blog:missing", UrlArgs::new()),
            Err(ReverseError::UnknownRoute("blog:missing".to_owned()))
        );
    }

    #[test]
    fn duplicate_names_are_rejected() {
        let mut registry = UrlRegistry::new();
        registry.insert("blog:post", "/posts").unwrap();
        assert_eq!(
            registry.insert("blog:post", "/other"),
            Err(ReverseError::DuplicateRoute("blog:post".to_owned()))
        );
    }

    #[test]
    fn reversed_urls_are_root_relative() {
        let registry = registry();
        let urls = [
            registry.reverse("blog:post_list", UrlArgs::new()).unwrap(),
            registry
                .reverse("blog:post_detail", UrlArgs::new().insert("post_id", 1))
                .unwrap(),
            registry
                .reverse("blog:files", UrlArgs::new().insert("path", "a/b"))
                .unwrap(),
            registry
                .reverse_with_query(
                    "blog:post_list",
                    UrlArgs::new(),
                    UrlArgs::new().insert("page", 2),
                )
                .unwrap(),
        ];
        for url in urls {
            assert!(
                url.as_str().starts_with('/'),
                "reversed URLs must be root-relative: {url}"
            );
        }
    }

    #[test]
    fn language_prefixes_apply_to_app_routes_only() {
        let mut registry = registry();
        registry
            .insert("i18n:set_language", "/i18n/language")
            .unwrap();
        registry.insert("admin:index", "/admin").unwrap();

        assert_eq!(
            registry
                .reverse_with_prefix("blog:post_list", UrlArgs::new(), Some("he"))
                .unwrap()
                .as_str(),
            "/he/blog/posts"
        );
        assert_eq!(
            registry
                .reverse_with_prefix(
                    "blog:post_detail",
                    UrlArgs::new().insert("post_id", 7),
                    Some("he")
                )
                .unwrap()
                .as_str(),
            "/he/blog/posts/7"
        );
        assert_eq!(
            registry
                .reverse_with_prefix("i18n:set_language", UrlArgs::new(), Some("he"))
                .unwrap()
                .as_str(),
            "/i18n/language"
        );
        assert_eq!(
            registry
                .reverse_with_prefix("admin:index", UrlArgs::new(), Some("he"))
                .unwrap()
                .as_str(),
            "/admin"
        );
    }

    #[test]
    fn language_prefixes_preserve_query_strings() {
        let registry = registry();
        assert_eq!(
            registry
                .reverse_with_query_and_prefix(
                    "blog:post_list",
                    UrlArgs::new(),
                    UrlArgs::new().insert("page", 2),
                    Some("he"),
                )
                .unwrap()
                .as_str(),
            "/he/blog/posts?page=2"
        );
    }

    #[test]
    fn escaped_braces_are_static_segments() {
        let mut registry = UrlRegistry::new();
        registry
            .insert("docs:braces", "/docs/{{hello}}")
            .expect("valid route");
        assert_eq!(
            registry
                .reverse("docs:braces", UrlArgs::new())
                .unwrap()
                .as_str(),
            "/docs/{hello}"
        );
    }

    #[test]
    fn route_names_and_paths_are_validated() {
        assert!(validate_route_name("post_detail").is_ok());
        assert!(validate_route_name("post-detail.2").is_ok());
        assert!(validate_route_name("").is_err());
        assert!(validate_route_name("blog:post").is_err());
        assert!(validate_route_path("/posts/{post_id}").is_ok());
        assert!(validate_route_path("posts").is_err());
        assert!(validate_route_path("/files/{*path}").is_ok());
        assert!(validate_route_path("/files/{*path}/more").is_err());
        assert!(validate_route_path("/posts/{id}/{id}").is_err());
    }

    fn template_meta_with_registry() -> crate::extractors::TemplateMeta {
        let mut meta = test_meta();
        meta.urls = Arc::new(registry());
        meta
    }

    fn template_meta_with_language_urls(
        mode: LanguagePrefixMode,
    ) -> crate::extractors::TemplateMeta {
        let mut meta = template_meta_with_registry();
        meta.language_urls = language_catalog(mode);
        meta
    }

    #[test]
    fn template_filter_reverses_with_args_macro() {
        let template = LinkTemplate {
            meta: template_meta_with_registry(),
        };
        let values = [("meta", &template.meta as &dyn std::any::Any)];
        let html = template.render_with_values(&values).unwrap();
        assert_eq!(html, r#"<a href="/blog/posts/7">post</a>"#);
    }

    #[test]
    fn template_filter_fails_loudly_for_unknown_routes() {
        let template = MissingLinkTemplate {
            meta: template_meta_with_registry(),
        };
        let values = [("meta", &template.meta as &dyn std::any::Any)];
        assert!(template.render_with_values(&values).is_err());
    }

    #[test]
    fn template_filter_reverses_explicit_language_urls() {
        let template = LanguageLinkTemplate {
            meta: template_meta_with_language_urls(LanguagePrefixMode::Required),
        };
        let values = [("meta", &template.meta as &dyn std::any::Any)];
        let html = template.render_with_values(&values).unwrap();
        assert_eq!(html, r#"<a href="/he/blog/posts">posts</a>"#);

        let template = LanguageLinkWithArgsTemplate {
            meta: template_meta_with_language_urls(LanguagePrefixMode::Required),
        };
        let values = [("meta", &template.meta as &dyn std::any::Any)];
        let html = template.render_with_values(&values).unwrap();
        assert_eq!(html, r#"<a href="/he/blog/posts/7">post</a>"#);
    }

    #[test]
    fn explicit_language_urls_use_the_default_canonical_form_in_optional_mode() {
        let template = DefaultLanguageLinkTemplate {
            meta: template_meta_with_language_urls(LanguagePrefixMode::Optional),
        };
        let values = [("meta", &template.meta as &dyn std::any::Any)];
        let html = template.render_with_values(&values).unwrap();
        assert_eq!(html, r#"<a href="/blog/posts">posts</a>"#);
    }

    #[test]
    fn explicit_language_urls_fail_when_prefixes_are_disabled() {
        let template = LanguageLinkTemplate {
            meta: template_meta_with_language_urls(LanguagePrefixMode::None),
        };
        let values = [("meta", &template.meta as &dyn std::any::Any)];
        assert!(template.render_with_values(&values).is_err());
    }

    #[test]
    fn explicit_language_urls_reject_unknown_languages() {
        let meta = template_meta_with_language_urls(LanguagePrefixMode::Required);
        assert_eq!(
            meta.reverse_for_language("de", "blog:post_list", UrlArgs::new()),
            Err(ReverseError::UnsupportedLanguage("de".to_owned()))
        );
    }

    #[test]
    fn query_values_are_appended_and_encoded() {
        let registry = registry();
        let url = registry
            .reverse_with_query(
                "blog:post_list",
                UrlArgs::new(),
                UrlArgs::new()
                    .insert("next", "/blog/posts/1?x=1")
                    .insert("q", "a b"),
            )
            .unwrap();
        assert_eq!(
            url.as_str(),
            "/blog/posts?next=%2Fblog%2Fposts%2F1%3Fx%3D1&q=a%20b"
        );
    }

    #[test]
    fn named_router_records_named_and_unnamed_routes() {
        let (_router, manifest) = AppRouter::new()
            .route("post_list", "/posts", get(|| async {}))
            .route_unnamed("/health", get(|| async {}))
            .into_parts();

        assert_eq!(
            manifest
                .routes()
                .iter()
                .map(|route| (route.name(), route.path()))
                .collect::<Vec<_>>(),
            vec![("post_list", "/posts")]
        );
        assert_eq!(manifest.unnamed_routes(), ["/health"]);
    }

    #[test]
    fn manifests_record_explicit_unnamed_routes() {
        let manifest = RouteManifest::new()
            .route("post_list", "/posts")
            .unnamed("/health")
            .merge(RouteManifest::new().unnamed("/ready"));

        assert_eq!(manifest.unnamed_routes(), ["/health", "/ready"]);
        assert!(!manifest.is_empty());
    }

    #[test]
    fn manifests_can_name_opaque_mounts() {
        let manifest = RouteManifest::new().mount("vendor", "/vendor");
        let names = manifest
            .routes()
            .iter()
            .map(|route| (route.name(), route.path()))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![("vendor", "/vendor"), ("vendor_path", "/vendor/{*path}")]
        );
    }

    #[test]
    fn manifest_namespaces_and_prefixes() {
        let manifest = RouteManifest::new()
            .route("post_list", "/posts")
            .route("post_detail", "/posts/{post_id}");
        let mut registry = UrlRegistry::new();
        registry.insert_manifest("blog", &manifest).unwrap();
        assert_eq!(
            registry
                .reverse("blog:post_detail", UrlArgs::new().insert("post_id", "abc"))
                .unwrap()
                .as_str(),
            "/posts/abc"
        );
    }

    #[test]
    fn manifest_at_prefixes_paths() {
        let manifest = RouteManifest::new()
            .route("index", "")
            .route("user_changelist", "/user/");
        let mut registry = UrlRegistry::new();
        registry
            .insert_manifest_at("admin", "/admin", &manifest)
            .unwrap();
        assert_eq!(
            registry
                .reverse("admin:index", UrlArgs::new())
                .unwrap()
                .as_str(),
            "/admin"
        );
        assert_eq!(
            registry
                .reverse("admin:user_changelist", UrlArgs::new())
                .unwrap()
                .as_str(),
            "/admin/user/"
        );
    }
}
