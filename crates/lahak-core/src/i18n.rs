use std::{borrow::Cow, collections::HashMap, convert::Infallible, fmt};

use axum::{
    extract::{FromRef, FromRequestParts, Query, State},
    http::{header, request::Parts, HeaderMap, StatusCode},
    response::{AppendHeaders, IntoResponse, Redirect, Response},
    routing::get,
    Extension, Router,
};
use cookie::{Cookie, SameSite};
use fluent::FluentValue;
use fluent_templates::{LanguageIdentifier, Loader};
use serde::Deserialize;
use time::Duration;

use crate::configuration::settings::{I18nSettings, LanguagePrefixMode, Settings};
use crate::extractors::{TemplateMeta, TemplateMetaExtensions, TemplateMetaProvider};
use crate::http::redirect::local_redirect_path;
use crate::state::AppState;

/// Re-export used by [`i18n_args!`] so callers do not need a direct `fluent`
/// dependency.
#[doc(hidden)]
pub use fluent;

#[allow(missing_docs)]
mod locale_data {
    fluent_templates::static_loader! {
        pub static LOCALES = {
            locales: "./locales",
            fallback_language: "en-US",
        };
    }
}

pub use locale_data::LOCALES;

/// Translation context attached to requests routed through a registered app.
/// The app catalog is consulted before the global core catalog.
#[derive(Clone)]
pub struct AppTranslationContext {
    app_id: String,
    loader: Option<&'static (dyn Loader + Send + Sync)>,
}

impl AppTranslationContext {
    /// Create a translation context for an app and its optional catalog.
    pub fn new(app_id: String, loader: Option<&'static (dyn Loader + Send + Sync)>) -> Self {
        Self { app_id, loader }
    }

    /// Stable app ID whose translations are active for this request.
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub(crate) fn try_lookup(
        &self,
        language: &LanguageIdentifier,
        text_id: &str,
    ) -> Option<String> {
        self.loader
            .and_then(|loader| loader.try_lookup(language, text_id))
            .or_else(|| LOCALES.try_lookup(language, text_id))
    }

    pub(crate) fn try_lookup_with_args(
        &self,
        language: &LanguageIdentifier,
        text_id: &str,
        args: &HashMap<Cow<'static, str>, FluentValue>,
    ) -> Option<String> {
        self.loader
            .and_then(|loader| loader.try_lookup_with_args(language, text_id, args))
            .or_else(|| LOCALES.try_lookup_with_args(language, text_id, args))
    }
}

impl fmt::Debug for AppTranslationContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppTranslationContext")
            .field("app_id", &self.app_id)
            .field("has_app_catalog", &self.loader.is_some())
            .finish()
    }
}

pub(crate) const LANGUAGE_COOKIE_NAME: &str = "lahak_language";

/// One configured language and its canonical URL segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageUrl {
    code: String,
    segment: String,
}

impl LanguageUrl {
    /// Configured BCP 47 language identifier.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Canonical URL segment for this language.
    pub fn segment(&self) -> &str {
        &self.segment
    }
}

/// Maps configured languages to URL segments and resolves request prefixes.
///
/// Canonical segments use the primary language subtag when it is unambiguous,
/// for example `en-US` becomes `en`. When several configured languages share a
/// primary subtag, the normalized full identifier is used instead, for example
/// `en-us` and `en-gb`. Configured identifiers and full identifiers are also
/// accepted as aliases and canonicalized by the redirect middleware.
#[derive(Clone, Debug)]
pub struct LanguageUrlCatalog {
    entries: Vec<LanguageUrl>,
    aliases: HashMap<String, usize>,
    default_code: String,
    mode: LanguagePrefixMode,
}

impl Default for LanguageUrlCatalog {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            aliases: HashMap::new(),
            default_code: String::new(),
            mode: LanguagePrefixMode::None,
        }
    }
}

impl LanguageUrlCatalog {
    /// Build a catalog from the i18n settings and parsed supported languages.
    pub fn new(
        settings: &I18nSettings,
        supported_languages: &[(String, LanguageIdentifier)],
    ) -> Result<Self, String> {
        let mut primary_counts = HashMap::<String, usize>::new();
        for (_, language) in supported_languages {
            *primary_counts
                .entry(language.language.to_string().to_ascii_lowercase())
                .or_default() += 1;
        }

        let mut entries = Vec::<LanguageUrl>::new();
        let mut aliases = HashMap::<String, usize>::new();

        for (code, language) in supported_languages {
            let primary = language.language.to_string().to_ascii_lowercase();
            let segment = if primary_counts.get(&primary) == Some(&1) {
                primary
            } else {
                code.to_ascii_lowercase()
            };

            if entries
                .iter()
                .any(|entry| entry.segment.eq_ignore_ascii_case(&segment))
            {
                return Err(format!(
                    "language URL segment `{segment}` is used by more than one supported language"
                ));
            }

            let index = entries.len();
            for alias in [
                segment.clone(),
                code.to_ascii_lowercase(),
                language.to_string().to_ascii_lowercase(),
            ] {
                if let Some(existing) = aliases.get(&alias) {
                    if *existing != index {
                        return Err(format!("language URL alias `{alias}` is ambiguous"));
                    }
                } else {
                    aliases.insert(alias, index);
                }
            }

            entries.push(LanguageUrl {
                code: code.clone(),
                segment,
            });
        }

        if settings.language_prefix != LanguagePrefixMode::None
            && !entries
                .iter()
                .any(|entry| entry.code.eq_ignore_ascii_case(&settings.language))
        {
            return Err(format!(
                "default language `{}` is not in i18n.supported_languages",
                settings.language
            ));
        }

        Ok(Self {
            entries,
            aliases,
            default_code: settings.language.clone(),
            mode: settings.language_prefix,
        })
    }

    /// Configured language URL entries.
    pub fn entries(&self) -> &[LanguageUrl] {
        &self.entries
    }

    /// Configured prefix mode.
    pub fn mode(&self) -> LanguagePrefixMode {
        self.mode
    }

    /// Return whether content URLs use language prefixes.
    pub fn uses_url_prefixes(&self) -> bool {
        self.mode != LanguagePrefixMode::None
    }

    /// Configured default language.
    pub fn default_code(&self) -> &str {
        &self.default_code
    }

    /// Resolve a URL segment or alias to a configured language.
    pub fn resolve(&self, segment: &str) -> Option<&LanguageUrl> {
        self.aliases
            .get(&segment.to_ascii_lowercase())
            .and_then(|index| self.entries.get(*index))
    }

    /// Return the canonical URL segment for a configured language.
    pub fn canonical_segment(&self, code: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|entry| entry.code.eq_ignore_ascii_case(code))
            .map(|entry| entry.segment.as_str())
    }

    /// Return the URL prefix used for a language, if it is prefixed.
    pub fn prefix_for_url(&self, code: &str) -> Option<&str> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.code.eq_ignore_ascii_case(code))?;
        match self.mode {
            LanguagePrefixMode::None => None,
            LanguagePrefixMode::Optional if entry.code.eq_ignore_ascii_case(&self.default_code) => {
                None
            }
            LanguagePrefixMode::Optional | LanguagePrefixMode::Required => Some(&entry.segment),
        }
    }

    /// Return the prefix used by unprefixed default-language URLs.
    pub fn default_prefix(&self) -> Option<&str> {
        self.prefix_for_url(&self.default_code)
    }

    /// Remove a known language prefix from a path while keeping its query.
    pub fn strip_known_prefix(&self, path: &str) -> (Option<&LanguageUrl>, String) {
        let Some(segment) = first_path_segment(path) else {
            return (None, path.to_owned());
        };
        let Some(language) = self.resolve(segment) else {
            return (None, path.to_owned());
        };
        (
            Some(language),
            remainder_after_first_segment(path, segment.len()),
        )
    }

    /// Build the URL for `path` in `code`'s language.
    ///
    /// An existing language prefix is replaced rather than duplicated.
    pub fn path_for_language(&self, path: &str, code: &str) -> String {
        let (_, rest) = self.strip_known_prefix(path);
        crate::urls::apply_language_prefix(&rest, self.prefix_for_url(code))
    }
}

/// Validate that configured language URL segments do not shadow framework or
/// app routes.
pub fn validate_language_prefixes(
    settings: &Settings,
    catalog: &LanguageUrlCatalog,
    registrations: &[crate::app::AppRegistration],
) -> Result<(), String> {
    if catalog.mode() == LanguagePrefixMode::None {
        return Ok(());
    }

    let mut reserved = vec!["i18n".to_owned(), "static".to_owned()];
    if let Some(admin_segment) = first_path_segment(&settings.application.admin_url) {
        reserved.push(admin_segment.to_owned());
    }

    for language in catalog.entries() {
        if reserved
            .iter()
            .any(|reserved| reserved.eq_ignore_ascii_case(language.segment()))
        {
            return Err(format!(
                "language URL segment `{}` is reserved by the framework",
                language.segment()
            ));
        }
    }

    for app in registrations {
        let paths = app
            .url_routes()
            .routes()
            .iter()
            .map(|route| route.path().to_owned())
            .chain(app.url_routes().unnamed_routes().iter().cloned());

        for path in paths {
            let path = crate::urls::join_root(app.url_root(), &path);
            if let Some(segment) = first_path_segment(&path) {
                if let Some(language) = catalog.resolve(segment) {
                    return Err(format!(
                        "language URL segment `{}` shadows route `{path}` in app `{}`",
                        language.segment(),
                        app.id()
                    ));
                }
            }
        }

        if let Some(segment) = first_path_segment(app.url_root()) {
            if let Some(language) = catalog.resolve(segment) {
                return Err(format!(
                    "language URL segment `{}` shadows the URL root of app `{}`",
                    language.segment(),
                    app.id()
                ));
            }
        }
    }

    Ok(())
}

pub(crate) fn first_path_segment(path: &str) -> Option<&str> {
    let path = path.strip_prefix('/')?;
    if path.is_empty() {
        return None;
    }
    Some(path.split(['/', '?']).next().unwrap_or_default())
}

pub(crate) fn remainder_after_first_segment(path: &str, segment_len: usize) -> String {
    let end = 1 + segment_len;
    let rest = path.get(end..).unwrap_or_default();
    if rest.is_empty() {
        "/".to_owned()
    } else if rest.starts_with('?') {
        format!("/{rest}")
    } else {
        rest.to_owned()
    }
}

/// Language information contributed to [`TemplateMeta`] for the current
/// request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct I18nContext {
    /// Negotiated language code.
    pub language: String,
    /// Text direction (`ltr` or `rtl`).
    pub direction: String,
    /// Languages available to the language switcher.
    pub supported_languages: Vec<String>,
    /// URL prefix used for this language, if the request is localized.
    pub url_prefix: Option<String>,
    /// Whether this request was routed through a language-prefixed branch.
    pub url_localized: bool,
}

impl I18nContext {
    /// Return the context used when language negotiation is unavailable.
    pub(crate) fn defaults(settings: &I18nSettings) -> Self {
        let language = settings.language.clone();
        let direction = language_direction(&language, &language, &settings.direction);
        Self {
            language,
            direction,
            supported_languages: Vec::new(),
            url_prefix: None,
            url_localized: false,
        }
    }

    /// Build the context for a language-prefixed route branch.
    pub(crate) fn for_language(
        settings: &I18nSettings,
        supported_languages: &[(String, LanguageIdentifier)],
        language: &str,
        url_prefix: Option<&str>,
    ) -> Self {
        let direction = language_direction(language, &settings.language, &settings.direction);
        Self {
            language: language.to_owned(),
            direction,
            supported_languages: supported_languages
                .iter()
                .map(|(code, _)| code.clone())
                .collect(),
            url_prefix: url_prefix.map(str::to_owned),
            url_localized: true,
        }
    }
}

/// Resolve language information from the request and the configured defaults.
pub(crate) fn resolve_i18n_context(
    settings: &I18nSettings,
    supported_languages: &[(String, LanguageIdentifier)],
    headers: &HeaderMap,
) -> I18nContext {
    if !settings.enabled {
        return I18nContext::defaults(settings);
    }

    let language = language_from_request(headers, &settings.language, supported_languages);
    let direction = language_direction(&language, &settings.language, &settings.direction);
    let supported_languages = supported_languages
        .iter()
        .map(|(code, _)| code.clone())
        .collect();

    I18nContext {
        language,
        direction,
        supported_languages,
        url_prefix: None,
        url_localized: false,
    }
}

/// Mount app routes below their configured language prefixes.
///
/// In optional mode the default language keeps its unprefixed root branch and
/// the other languages are mounted below their prefixes. In required mode
/// every language, including the default, is mounted below a prefix. When URL
/// prefixes are disabled the routes are returned unchanged.
pub fn localize_routes(routes: Router<AppState>, state: &AppState) -> Router<AppState> {
    if !state.settings.i18n.enabled || !state.language_urls.uses_url_prefixes() {
        return routes;
    }

    let supported = state.supported_languages.as_slice();
    let mut localized: Option<Router<AppState>> = None;

    for language in state.language_urls.entries() {
        if state
            .language_urls
            .prefix_for_url(language.code())
            .is_some()
        {
            continue;
        }
        let context =
            I18nContext::for_language(&state.settings.i18n, supported, language.code(), None);
        let branch = routes.clone().layer(Extension(context));
        localized = Some(match localized {
            Some(existing) => existing.merge(branch),
            None => branch,
        });
    }

    for language in state.language_urls.entries() {
        let Some(prefix) = state.language_urls.prefix_for_url(language.code()) else {
            continue;
        };
        let context = I18nContext::for_language(
            &state.settings.i18n,
            supported,
            language.code(),
            Some(prefix),
        );
        let branch = routes.clone().layer(Extension(context));
        let nested = Router::new().nest(&format!("/{prefix}"), branch);
        localized = Some(match localized {
            Some(existing) => existing.merge(nested),
            None => nested,
        });
    }

    localized.unwrap_or_else(Router::new)
}

/// The built-in provider that negotiates the request language.
pub struct I18nProvider;

#[async_trait::async_trait]
impl TemplateMetaProvider for I18nProvider {
    async fn contribute(
        &self,
        state: &AppState,
        parts: &Parts,
        extensions: &mut TemplateMetaExtensions,
    ) {
        if extensions.get::<I18nContext>().is_none() {
            extensions.insert(resolve_i18n_context(
                &state.settings.i18n,
                &state.supported_languages,
                &parts.headers,
            ));
        }
    }
}

/// The language selected for the current request.
///
/// This is a lightweight alternative to extracting the full [`TemplateMeta`]
/// when a handler only needs the language, for example an API endpoint or a
/// redirect. When language negotiation is disabled, it returns the configured
/// site language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentLanguage {
    /// Negotiated language code.
    pub code: String,
    /// Text direction (`ltr` or `rtl`).
    pub direction: String,
    /// URL prefix used for this language, if the request is localized.
    pub url_prefix: Option<String>,
}

impl<S> FromRequestParts<S> for CurrentLanguage
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let context = parts.extensions.get::<I18nContext>().cloned().or_else(|| {
            parts
                .extensions
                .get::<TemplateMetaExtensions>()
                .and_then(|extensions| extensions.get::<I18nContext>())
                .cloned()
        });

        let context = match context {
            Some(context) => context,
            None => {
                let context = resolve_i18n_context(
                    &app_state.settings.i18n,
                    &app_state.supported_languages,
                    &parts.headers,
                );
                parts
                    .extensions
                    .get_or_insert_default::<TemplateMetaExtensions>()
                    .insert(context.clone());
                context
            }
        };

        Ok(Self {
            code: context.language,
            direction: context.direction,
            url_prefix: context.url_prefix,
        })
    }
}

/// Find the configured spelling of a requested language.
///
/// Exact matches win. When there is no exact match, a language-only match is
/// used, so `he-IL` selects the configured `he` locale.
pub(crate) fn find_supported_language(
    supported_languages: &[(String, LanguageIdentifier)],
    requested: &str,
) -> Option<String> {
    let requested = requested.parse::<LanguageIdentifier>().ok()?;
    supported_languages
        .iter()
        .find(|(_, language)| *language == requested)
        .or_else(|| {
            supported_languages
                .iter()
                .find(|(_, language)| language.language == requested.language)
        })
        .map(|(language, _)| language.clone())
}

fn language_from_request(
    headers: &HeaderMap,
    default_language: &str,
    supported_languages: &[(String, LanguageIdentifier)],
) -> String {
    let find_supported = |requested: &str| find_supported_language(supported_languages, requested);

    if let Some(language) =
        cookie_value(headers, LANGUAGE_COOKIE_NAME).and_then(|language| find_supported(&language))
    {
        return language;
    }

    if let Some(accept_language) = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|value| value.to_str().ok())
    {
        let mut choices = accept_language
            .split(',')
            .filter_map(|part| {
                let mut pieces = part.split(';');
                let language = pieces.next()?.trim();
                if language.is_empty() || language == "*" {
                    return None;
                }
                let quality = pieces
                    .find_map(|piece| piece.trim().strip_prefix("q="))
                    .map(str::parse::<f32>)
                    .transpose()
                    .ok()?
                    .unwrap_or(1.0);
                (quality > 0.0 && quality <= 1.0).then_some((language, quality))
            })
            .collect::<Vec<_>>();
        choices.sort_by(|left, right| right.1.total_cmp(&left.1));

        for (language, _) in choices {
            if let Some(language) = find_supported(language) {
                return language;
            }
        }
    }

    find_supported(default_language)
        .or_else(|| {
            supported_languages
                .first()
                .map(|(language, _)| language.clone())
        })
        .unwrap_or_else(|| default_language.to_owned())
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find(|(cookie_name, _)| *cookie_name == name)
        .map(|(_, value)| value.trim().to_owned())
}

pub(crate) fn language_direction(
    language: &str,
    default_language: &str,
    default_direction: &str,
) -> String {
    if matches!(
        language
            .split('-')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "ar" | "fa" | "he" | "ps" | "sd" | "ur" | "yi"
    ) {
        "rtl".to_owned()
    } else if language.eq_ignore_ascii_case(default_language) {
        default_direction.to_owned()
    } else {
        "ltr".to_owned()
    }
}

/// Routes that let a visitor change their language preference.
///
/// The default Lahak server mounts these routes when `i18n.enabled` is true.
/// Custom stacks can mount them with `Router::merge(lahak_core::i18n::routes())`.
pub fn routes() -> Router<AppState> {
    Router::new().route("/i18n/language", get(set_language))
}

/// Named routes contributed by the core i18n integration.
pub fn route_manifest() -> crate::urls::RouteManifest {
    crate::urls::RouteManifest::new().route("set_language", "/i18n/language")
}

#[derive(Debug, Deserialize)]
struct LanguageSelection {
    language: String,
    next: Option<String>,
}

/// Store the selected language in the `lahak_language` cookie and return the
/// visitor to the page they came from.
async fn set_language(
    State(app_state): State<AppState>,
    Query(selection): Query<LanguageSelection>,
    headers: HeaderMap,
) -> Response {
    if !app_state.settings.i18n.enabled {
        return StatusCode::NOT_FOUND.into_response();
    }

    let Some(language) =
        find_supported_language(&app_state.supported_languages, &selection.language)
    else {
        return (StatusCode::BAD_REQUEST, "unsupported language").into_response();
    };

    let target = selection
        .next
        .as_deref()
        .and_then(local_redirect_path)
        .or_else(|| referer_path(&headers))
        .unwrap_or_else(|| "/".to_owned());
    let target = if app_state.language_urls.uses_url_prefixes()
        && !is_framework_path(&app_state.settings, &target)
    {
        app_state
            .language_urls
            .path_for_language(&target, &language)
    } else {
        target
    };

    let cookie = Cookie::build((LANGUAGE_COOKIE_NAME, language))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(app_state.settings.application.production)
        .max_age(Duration::days(365))
        .build();

    (
        AppendHeaders([(header::SET_COOKIE, cookie.encoded().to_string())]),
        Redirect::to(&target),
    )
        .into_response()
}

/// Return whether a path belongs to a framework-owned, unprefixed surface.
fn is_framework_path(settings: &Settings, path: &str) -> bool {
    let path = path.split('?').next().unwrap_or(path);
    let admin_url = settings.application.admin_url.trim_end_matches('/');
    let in_admin =
        !admin_url.is_empty() && (path == admin_url || path.starts_with(&format!("{admin_url}/")));
    in_admin
        || path == "/i18n"
        || path.starts_with("/i18n/")
        || path == "/static"
        || path.starts_with("/static/")
        || path == "/css"
        || path.starts_with("/css/")
        || path == "/js"
        || path.starts_with("/js/")
}

/// Accept only a same-site absolute path, never an absolute URL or a
/// protocol-relative URL.
fn referer_path(headers: &HeaderMap) -> Option<String> {
    let referer = headers.get(header::REFERER)?.to_str().ok()?;
    let uri = referer.parse::<axum::http::Uri>().ok()?;
    local_redirect_path(uri.path_and_query()?.as_str())
}

/// A helper macro to simplify creation of arguments for i18n translations.
///
/// It uses a `HashMap`, as expected by `TemplateMeta::fluent_with_args`.
///
/// # Example
///
/// ```rust,ignore
/// use crate::i18n_args;
///
/// let mut args = i18n_args![
///     "name" => "John",
///     "emailCount" => 5
/// ];
///
/// ```
#[macro_export]
macro_rules! i18n_args {
    ( $($key:expr => $value:expr),* ) => {
        {
            #[allow(unused_mut)]
            let mut args: std::collections::HashMap<std::borrow::Cow<'static, str>, $crate::i18n::fluent::FluentValue> = std::collections::HashMap::new();
            $(
                let _ = args.insert(std::borrow::Cow::Owned($key.to_string()), $value.into());
            )*
            args
        }
    };
}

/// Translates a message ID in an Askama template.
///
/// `TemplateResponse` supplies the template's `meta` field through Askama's
/// runtime values. Interpolation arguments are optional.
///
/// The macro-generated filter value is re-exported as `i18n::t`.
#[allow(missing_docs)]
mod filter {
    use super::*;

    #[askama::filter_fn]
    pub fn t(
        text_id: impl fmt::Display,
        values: &dyn askama::Values,
        #[optional(std::collections::HashMap::new())] args: HashMap<
            Cow<'static, str>,
            FluentValue<'filter>,
        >,
    ) -> askama::Result<String> {
        let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
        let text_id = text_id.to_string();
        Ok(meta.fluent_with_args(&text_id, args))
    }
}

pub use filter::t;

#[cfg(test)]
mod tests {
    use axum::http::{header, HeaderMap, HeaderValue};
    use axum::Router;
    use fluent_templates::LanguageIdentifier;

    use super::{
        language_direction, language_from_request, referer_path, resolve_i18n_context,
        validate_language_prefixes, LanguageUrlCatalog,
    };
    use crate::app::AppRegistration;
    use crate::configuration::settings::{I18nSettings, LanguagePrefixMode};
    use crate::configuration::Settings;
    use crate::state::AppState;
    use crate::urls::RouteManifest;

    fn supported() -> Vec<(String, LanguageIdentifier)> {
        ["en-US", "he", "fr"]
            .into_iter()
            .map(|language| {
                (
                    language.to_owned(),
                    language.parse::<LanguageIdentifier>().unwrap(),
                )
            })
            .collect()
    }

    fn catalog(languages: &[&str], default: &str, mode: LanguagePrefixMode) -> LanguageUrlCatalog {
        let supported = languages
            .iter()
            .map(|language| {
                (
                    (*language).to_owned(),
                    language.parse::<LanguageIdentifier>().unwrap(),
                )
            })
            .collect::<Vec<_>>();
        let settings = I18nSettings {
            language: default.to_owned(),
            supported_languages: languages
                .iter()
                .map(|language| (*language).to_owned())
                .collect(),
            language_prefix: mode,
            ..I18nSettings::default()
        };
        LanguageUrlCatalog::new(&settings, &supported).unwrap()
    }

    #[test]
    fn cookie_takes_precedence_over_accept_language() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("lahak_language=he"),
        );
        headers.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_static("fr;q=1"));

        assert_eq!(language_from_request(&headers, "en-US", &supported()), "he");
    }

    #[test]
    fn accept_language_uses_quality_and_regional_fallback() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ACCEPT_LANGUAGE,
            HeaderValue::from_static("de, he-IL;q=0.8, en;q=0.5"),
        );

        assert_eq!(language_from_request(&headers, "en-US", &supported()), "he");
    }

    #[test]
    fn unsupported_values_fall_back_to_configured_language() {
        let mut headers = HeaderMap::new();
        headers.insert(header::ACCEPT_LANGUAGE, HeaderValue::from_static("de"));

        assert_eq!(
            language_from_request(&headers, "en-US", &supported()),
            "en-US"
        );
    }

    #[test]
    fn direction_follows_selected_language() {
        assert_eq!(language_direction("he", "en-US", "ltr"), "rtl");
        assert_eq!(language_direction("en-US", "en-US", "ltr"), "ltr");
    }

    #[test]
    fn disabled_i18n_uses_site_defaults_and_no_options() {
        let settings = I18nSettings {
            enabled: false,
            ..I18nSettings::default()
        };
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("lahak_language=he"),
        );

        let context = resolve_i18n_context(&settings, &supported(), &headers);

        assert_eq!(context.language, settings.language);
        assert_eq!(context.direction, settings.direction);
        assert!(context.supported_languages.is_empty());
    }

    #[test]
    fn referer_path_uses_the_local_path_and_query() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::REFERER,
            HeaderValue::from_static("http://127.0.0.1:8000/posts/42?page=2"),
        );

        assert_eq!(referer_path(&headers), Some("/posts/42?page=2".to_owned()));
    }

    #[test]
    fn referer_with_an_absolute_path_is_still_local() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::REFERER,
            HeaderValue::from_static("https://elsewhere.example/phish"),
        );

        assert_eq!(referer_path(&headers), Some("/phish".to_owned()));
    }

    #[test]
    fn catalog_uses_short_segments_when_unambiguous() {
        let catalog = catalog(&["en-US", "he"], "en-US", LanguagePrefixMode::Optional);

        assert_eq!(catalog.canonical_segment("en-US"), Some("en"));
        assert_eq!(catalog.canonical_segment("he"), Some("he"));
        assert_eq!(catalog.resolve("en").unwrap().code(), "en-US");
        assert_eq!(catalog.resolve("en-US").unwrap().code(), "en-US");
        assert_eq!(catalog.resolve("EN").unwrap().code(), "en-US");
    }

    #[test]
    fn catalog_uses_full_segments_when_the_primary_subtag_is_ambiguous() {
        let catalog = catalog(&["en-US", "en-GB"], "en-US", LanguagePrefixMode::Required);

        assert_eq!(catalog.canonical_segment("en-US"), Some("en-us"));
        assert_eq!(catalog.canonical_segment("en-GB"), Some("en-gb"));
        assert!(catalog.resolve("en").is_none());
        assert_eq!(catalog.resolve("en-GB").unwrap().code(), "en-GB");
    }

    #[test]
    fn catalog_modes_choose_the_correct_prefix() {
        let optional = catalog(&["en-US", "he"], "en-US", LanguagePrefixMode::Optional);
        assert_eq!(optional.prefix_for_url("en-US"), None);
        assert_eq!(optional.prefix_for_url("he"), Some("he"));

        let required = catalog(&["en-US", "he"], "en-US", LanguagePrefixMode::Required);
        assert_eq!(required.prefix_for_url("en-US"), Some("en"));
        assert_eq!(required.prefix_for_url("he"), Some("he"));
    }

    #[test]
    fn path_for_language_replaces_prefixes_and_keeps_the_query() {
        let optional = catalog(&["en-US", "he"], "en-US", LanguagePrefixMode::Optional);
        assert_eq!(
            optional.path_for_language("/he/posts/?page=2", "en-US"),
            "/posts/?page=2"
        );
        assert_eq!(
            optional.path_for_language("/posts/?page=2", "he"),
            "/he/posts/?page=2"
        );

        let required = catalog(&["en-US", "he"], "en-US", LanguagePrefixMode::Required);
        assert_eq!(
            required.path_for_language("/he/posts/?page=2", "en-US"),
            "/en/posts/?page=2"
        );
    }

    #[test]
    fn catalog_rejects_a_default_language_that_is_not_supported() {
        let supported = vec![("he".to_owned(), "he".parse::<LanguageIdentifier>().unwrap())];
        let settings = I18nSettings {
            language: "en-US".to_owned(),
            supported_languages: vec!["he".to_owned()],
            language_prefix: LanguagePrefixMode::Required,
            ..I18nSettings::default()
        };

        assert!(LanguageUrlCatalog::new(&settings, &supported).is_err());
    }

    #[test]
    fn language_prefix_validation_rejects_colliding_app_routes() {
        let catalog = catalog(&["en-US", "he"], "en-US", LanguagePrefixMode::Required);
        let app = AppRegistration::new("blog", "", Router::<AppState>::new()).with_url_routes(
            RouteManifest::new()
                .route("post_list", "/en/posts")
                .unnamed("/he/health"),
        );

        let error = validate_language_prefixes(&Settings::default(), &catalog, &[app]).unwrap_err();
        assert!(error.contains("/en/posts"), "{error}");
    }

    #[test]
    fn language_prefix_validation_rejects_framework_collisions() {
        let english = catalog(&["en-US"], "en-US", LanguagePrefixMode::Required);
        let mut settings = Settings::default();
        settings.application.admin_url = "/admin".to_owned();

        assert!(validate_language_prefixes(&settings, &english, &[]).is_ok());

        let mut admin_catalog = catalog(&["en-US"], "en-US", LanguagePrefixMode::Required);
        admin_catalog.entries[0].segment = "admin".to_owned();
        assert!(validate_language_prefixes(&settings, &admin_catalog, &[]).is_err());
    }
}
