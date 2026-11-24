use std::{borrow::Cow, collections::HashMap, fmt};

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{AppendHeaders, IntoResponse, Redirect, Response},
    routing::get,
    Router,
};
use cookie::{Cookie, SameSite};
use fluent::FluentValue;
use fluent_templates::{LanguageIdentifier, Loader};
use serde::Deserialize;
use time::Duration;

use crate::extractors::{find_supported_language, TemplateMeta, LANGUAGE_COOKIE_NAME};
use crate::state::AppState;

/// Re-export used by [`i18n_args!`] so callers do not need a direct `fluent`
/// dependency.
#[doc(hidden)]
pub use fluent;

fluent_templates::static_loader! {
    pub static LOCALES = {
        locales: "./locales",
        fallback_language: "en-US",
    };
}

/// Translation context attached to requests routed through a registered app.
/// The app catalog is consulted before the global core catalog.
#[derive(Clone)]
pub struct AppTranslationContext {
    app_id: String,
    loader: Option<&'static (dyn Loader + Send + Sync)>,
}

impl AppTranslationContext {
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

/// Routes that let a visitor change their language preference.
///
/// The default Lahak server mounts these routes. Custom stacks can mount them
/// with `Router::merge(lahak_core::i18n::routes())`.
pub fn routes() -> Router<AppState> {
    Router::new().route("/i18n/language", get(set_language))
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
    let Some(language) =
        find_supported_language(&app_state.supported_languages, &selection.language)
    else {
        return (StatusCode::BAD_REQUEST, "unsupported language").into_response();
    };

    let target = selection
        .next
        .as_deref()
        .and_then(local_path)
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
fn local_path(value: &str) -> Option<String> {
    let uri = value.parse::<axum::http::Uri>().ok()?;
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

fn referer_path(headers: &HeaderMap) -> Option<String> {
    let referer = headers.get(header::REFERER)?.to_str().ok()?;
    let uri = referer.parse::<axum::http::Uri>().ok()?;
    local_path(uri.path_and_query()?.as_str())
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

#[cfg(test)]
mod tests {
    use axum::http::{header, HeaderMap, HeaderValue};

    use super::{local_path, referer_path};

    #[test]
    fn local_paths_are_accepted() {
        assert_eq!(local_path("/"), Some("/".to_owned()));
        assert_eq!(
            local_path("/posts/42?page=2"),
            Some("/posts/42?page=2".to_owned())
        );
    }

    #[test]
    fn absolute_and_protocol_relative_urls_are_rejected() {
        assert_eq!(local_path("https://example.com/"), None);
        assert_eq!(local_path("//example.com/"), None);
        assert_eq!(local_path("/\\example.com"), None);
        assert_eq!(local_path("/path\r\nX-Test: injected"), None);
        assert_eq!(local_path("relative/path"), None);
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
