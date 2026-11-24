use std::collections::HashMap;
use std::sync::Arc;

use crate::csrf::{verify_fallback, CsrfFallbacks};
use crate::messages::{get_messages, Message};

use super::forms::CsrfProtected;
use super::i18n::{AppTranslationContext, LOCALES};
use super::state::AppState;

use axum::extract::{FromRef, FromRequest, FromRequestParts, OriginalUri, Request};
use axum::http::{header, request::Parts, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, RequestPartsExt};
use axum_csrf::CsrfToken;
use axum_extra::extract::Form;
use fluent::FluentValue;
use fluent_templates::Loader;
use serde_json::Value as JsonValue;
use tower_sessions::Session;
use unic_langid::{LanguageIdentifier, LanguageIdentifierError};

pub struct CsrfProtectedForm<T>(pub T);

/// The small, presentation-oriented subset of the authenticated user exposed
/// to shared templates.  Keeping this type in core prevents the reusable web
/// primitives from depending on a particular authentication implementation.
#[derive(Clone, Debug)]
pub struct TemplateUser {
    pub username: String,
    pub email: String,
}

impl<S, T> FromRequest<S> for CsrfProtectedForm<T>
where
    S: Send + Sync,
    T: CsrfProtected + serde::de::DeserializeOwned + Send + 'static,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let (mut parts, body) = req.into_parts();
        let token = CsrfToken::from_request_parts(&mut parts, state)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;
        let fallbacks = parts.extensions.get::<Arc<CsrfFallbacks>>().cloned();
        let headers = parts.headers.clone();
        let Form(form) = Form::<T>::from_request(Request::from_parts(parts, body), state)
            .await
            .map_err(|rejection| rejection.into_response())?;
        if token.verify(form.authentication_token()).is_err()
            && !fallbacks.is_some_and(|fallbacks| {
                verify_fallback(&headers, &fallbacks, form.authentication_token())
            })
        {
            return Err(StatusCode::FORBIDDEN.into_response());
        }
        Ok(Self(form))
    }
}

/// One language the site can be displayed in, prepared for a selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageOption {
    /// BCP 47 language identifier, for example `en-US` or `he`.
    pub code: String,
    /// Human-readable language name resolved from the Fluent catalog.
    pub name: String,
    /// Whether this language is selected for the current request.
    pub current: bool,
}

/// Metadata for template rendering, including app-scoped localization and user
/// information.
///
/// This struct is extracted from Axum request parts and provides utilities for
/// internationalization (i18n) using Fluent templates, as well as authentication state.
#[derive(Debug)]
pub struct TemplateMeta {
    /// The language code (e.g., "en", "he")
    pub language: String,
    /// Text direction for the language (e.g., "ltr", "rtl")
    pub direction: String,
    /// The original request path and query string.
    ///
    /// This keeps the full path for routes inside a nested app router.
    /// Templates use this to return visitors to the current page after
    /// changing a preference such as the site language.
    pub path: String,
    /// The name of the site from application settings
    pub site_name: String,
    /// Whether debug mode is enabled
    pub debug: bool,
    /// Languages configured for the site, with their display names.
    pub supported_languages: Vec<LanguageOption>,
    /// Parsed language identifier for Fluent lookups
    parsed_lang: Result<LanguageIdentifier, LanguageIdentifierError>,
    translation_context: Option<AppTranslationContext>,
    /// The authenticated user, if any
    pub user: Option<TemplateUser>,
    /// The session
    pub session: Session,
    /// messages from the session for the current request, added here to be available in templates
    pub messages: Option<Vec<Message>>,
}

pub(crate) const LANGUAGE_COOKIE_NAME: &str = "lahak_language";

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

fn language_direction(language: &str, default_language: &str, default_direction: &str) -> String {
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

fn language_display_name(
    translation_context: Option<&AppTranslationContext>,
    code: &str,
) -> String {
    let Ok(language) = code.parse::<LanguageIdentifier>() else {
        return code.to_owned();
    };
    let text_id = format!("language-{code}");
    let name = match translation_context {
        Some(context) => context.try_lookup(&language, &text_id),
        None => LOCALES.try_lookup(&language, &text_id),
    };
    name.unwrap_or_else(|| code.to_owned())
}

#[cfg(test)]
pub(crate) fn test_meta() -> TemplateMeta {
    use std::sync::Arc;

    use tower_sessions::{MemoryStore, Session};

    TemplateMeta {
        language: "en-US".to_owned(),
        direction: "ltr".to_owned(),
        path: "/".to_owned(),
        site_name: "Test".to_owned(),
        debug: false,
        supported_languages: vec![],
        parsed_lang: "en-US".parse(),
        translation_context: None,
        user: None,
        session: Session::new(None, Arc::new(MemoryStore::default()), None),
        messages: None,
    }
}

impl TemplateMeta {
    /// Looks up a localized string by its text ID, trying the current app's
    /// catalog before the global catalog.
    ///
    /// # Arguments
    ///
    /// * `text_id` - The identifier for the text to look up in the Fluent localization files
    ///
    /// # Returns
    ///
    /// The localized string for the current language, or the `text_id` itself if the language
    /// could not be parsed or the translation is not found.
    ///
    /// # Example
    ///
    /// In an Askama template:
    /// ```html
    /// <h1>{{meta.fluent("hello-world")}}</h1>
    /// ```
    pub fn fluent(&self, text_id: &str) -> String {
        if self.parsed_lang.is_err() {
            return text_id.to_owned();
        }
        // TODO: handle cases where language could not be parsed
        let lang = self.parsed_lang.as_ref().unwrap();

        let translation = match &self.translation_context {
            Some(context) => context.try_lookup(lang, text_id),
            None => LOCALES.try_lookup(lang, text_id),
        };
        translation.unwrap_or_else(|| text_id.to_owned())
    }

    /// Looks up a localized string by its text ID with interpolation arguments.
    ///
    /// # Arguments
    ///
    /// * `text_id` - The identifier for the text to look up in the Fluent localization files
    /// * `args` - A HashMap of argument names to FluentValues for interpolation
    ///
    /// # Returns
    ///
    /// The localized and interpolated string for the current language, or the `text_id` itself
    /// if the language could not be parsed or the translation is not found.
    ///
    /// # Example
    ///
    /// In an Askama template:
    /// ```html
    /// <p>{{meta.fluent_with_args("hello-user", i18n_args!("name" => "Alice"))}}</p>
    /// ```
    ///
    /// Or with validator error params using `to_fluent_args`:
    /// ```html
    /// <p>{{meta.fluent_with_args(error.code, meta.to_fluent_args(error.params))}}</p>
    /// ```
    pub fn fluent_with_args(
        &self,
        text_id: &str,
        args: HashMap<std::borrow::Cow<'static, str>, FluentValue>,
    ) -> String {
        self.fluent_with_args_ref(text_id, &args)
    }

    /// Looks up a localized string using a borrowed interpolation argument map.
    pub fn fluent_with_args_ref(
        &self,
        text_id: &str,
        args: &HashMap<std::borrow::Cow<'static, str>, FluentValue>,
    ) -> String {
        if self.parsed_lang.is_err() {
            return text_id.to_owned();
        }
        let lang = self.parsed_lang.as_ref().unwrap();

        let translation = match &self.translation_context {
            Some(context) => context.try_lookup_with_args(lang, text_id, args),
            None => LOCALES.try_lookup_with_args(lang, text_id, args),
        };
        translation.unwrap_or_else(|| text_id.to_owned())
    }

    /// Returns whether a user is currently authenticated.
    ///
    /// # Returns
    ///
    /// `true` if a user is logged in, `false` otherwise.
    pub fn is_authenticated(&self) -> bool {
        self.user.is_some()
    }

    /// Returns whether the current session is anonymous (no user logged in).
    ///
    /// # Returns
    ///
    /// `true` if no user is logged in, `false` otherwise.
    pub fn is_anonymous(&self) -> bool {
        self.user.is_none()
    }

    /// Converts a HashMap of JSON values to Fluent arguments.
    ///
    /// This is useful for converting validator error parameters (which use `serde_json::Value`)
    /// to the format expected by `fluent_with_args`.
    ///
    /// # Arguments
    ///
    /// * `args` - A HashMap with JSON values, typically from validator error params
    ///
    /// # Returns
    ///
    /// A HashMap with FluentValues that can be passed to `fluent_with_args`.
    ///
    /// # Conversion Rules
    ///
    /// - Strings are converted to `FluentValue::String`
    /// - Numbers (i64/f64) are converted to `FluentValue::Number`
    /// - Booleans are converted to string representations
    /// - Other types are converted to strings using `to_string()`
    ///
    /// # Example
    ///
    /// In an Askama template (for displaying validation errors):
    /// ```html
    /// {% for error in errors %}
    ///   <p>{{meta.fluent_with_args(error.code, meta.to_fluent_args(error.params))}}</p>
    /// {% endfor %}
    /// ```
    pub fn to_fluent_args(
        &self,
        args: &HashMap<std::borrow::Cow<'_, str>, JsonValue>,
    ) -> HashMap<std::borrow::Cow<'static, str>, FluentValue<'static>> {
        args.iter()
            .map(|(k, v)| {
                let key = std::borrow::Cow::Owned(k.to_string());
                let value = match v {
                    JsonValue::String(s) => FluentValue::String(std::borrow::Cow::Owned(s.clone())),
                    JsonValue::Number(n) => {
                        if let Some(i) = n.as_i64() {
                            FluentValue::Number(i.into())
                        } else if let Some(f) = n.as_f64() {
                            FluentValue::Number(f.into())
                        } else {
                            FluentValue::String(std::borrow::Cow::Owned(n.to_string()))
                        }
                    }
                    JsonValue::Bool(b) => {
                        FluentValue::String(std::borrow::Cow::Owned(b.to_string()))
                    }
                    _ => FluentValue::String(std::borrow::Cow::Owned(v.to_string())),
                };
                (key, value)
            })
            .collect()
    }
}

impl<S> FromRequestParts<S> for TemplateMeta
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = (StatusCode, &'static str);

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let original_uri = parts
            .extensions
            .get::<OriginalUri>()
            .map(|original| original.0.clone())
            .unwrap_or_else(|| parts.uri.clone());
        let path = original_uri
            .path_and_query()
            .map(|path| path.as_str().to_owned())
            .unwrap_or_else(|| "/".to_owned());
        let configured_language = &app_state.settings.i18n.language;
        let lang = language_from_request(
            &parts.headers,
            configured_language,
            &app_state.supported_languages,
        );
        let parsed_lang = lang.parse::<LanguageIdentifier>();
        let user = parts
            .extensions
            .get::<Option<TemplateUser>>()
            .cloned()
            .unwrap_or(None);
        let translation_context = parts.extensions.get::<AppTranslationContext>().cloned();
        let Extension(session) = parts
            .extract::<Extension<Session>>()
            .await
            .map_err(|_| (StatusCode::BAD_REQUEST, "Error extracting session"))?;

        let messages = get_messages(&session).await;
        let direction = language_direction(
            &lang,
            configured_language,
            &app_state.settings.i18n.direction,
        );
        let supported_languages = app_state
            .supported_languages
            .iter()
            .map(|(code, _)| LanguageOption {
                code: code.clone(),
                name: language_display_name(translation_context.as_ref(), code),
                current: code == &lang,
            })
            .collect();

        Ok(Self {
            language: lang,
            direction,
            path,
            site_name: app_state.settings.application.site_name,
            debug: app_state.settings.application.debug,
            supported_languages,
            parsed_lang,
            translation_context,
            user,
            session,
            messages,
        })
    }
}

#[cfg(test)]
mod language_tests {
    use super::{language_direction, language_from_request};
    use axum::http::{header, HeaderMap, HeaderValue};
    use unic_langid::LanguageIdentifier;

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
}
