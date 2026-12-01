use std::{borrow::Cow, collections::HashMap, convert::Infallible, fmt};

use axum::{
    extract::{FromRef, FromRequestParts, Query, State},
    http::{header, request::Parts, HeaderMap, StatusCode},
    response::{AppendHeaders, IntoResponse, Redirect, Response},
    routing::get,
    Router,
};
use cookie::{Cookie, SameSite};
use fluent::FluentValue;
use fluent_templates::{LanguageIdentifier, Loader};
use serde::Deserialize;
use time::Duration;

use crate::configuration::settings::I18nSettings;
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
    }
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
}

impl<S> FromRequestParts<S> for CurrentLanguage
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let context = parts
            .extensions
            .get::<TemplateMetaExtensions>()
            .and_then(|extensions| extensions.get::<I18nContext>())
            .cloned();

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
    use fluent_templates::LanguageIdentifier;

    use super::{language_direction, language_from_request, referer_path, resolve_i18n_context};
    use crate::configuration::settings::I18nSettings;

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
}
