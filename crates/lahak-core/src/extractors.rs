use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use crate::csrf::{verify_fallback, CsrfFallbacks};
use crate::http::redirect::encode_query_value;
use crate::messages::{get_messages, Message};

use super::forms::CsrfProtected;
use super::i18n::{
    resolve_i18n_context, AppTranslationContext, I18nContext, LanguageUrlCatalog, LOCALES,
};
use super::l10n::Formatter as L10nFormatter;
use super::state::AppState;
use super::urls::{ReverseError, Url, UrlArgs, UrlRegistry};

use axum::extract::{FromRef, FromRequest, FromRequestParts, OriginalUri, Request};
use axum::http::{request::Parts, Extensions, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, RequestPartsExt};
use axum_csrf::CsrfToken;
use axum_extra::extract::Form;
use fluent::FluentValue;
use fluent_templates::Loader;
use serde_json::Value as JsonValue;
use tower_sessions::Session;
use unic_langid::{LanguageIdentifier, LanguageIdentifierError};

/// Extracted form that verified its CSRF token before deserialization.
pub struct CsrfProtectedForm<T>(pub T);

/// The small, presentation-oriented subset of the authenticated user exposed
/// to shared templates.  Keeping this type in core prevents the reusable web
/// primitives from depending on a particular authentication implementation.
#[derive(Clone, Debug)]
pub struct TemplateUser {
    /// Login name.
    pub username: String,
    /// Email address.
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
    /// Shareable URL for this language's version of the current page.
    pub url: String,
}

/// Typed values contributed to [`TemplateMeta`] by providers or route middleware.
///
/// Values are stored by type, so every app can contribute its own metadata
/// without coordinating with the rest of the application.
#[derive(Clone, Default)]
pub struct TemplateMetaExtensions {
    values: Extensions,
}

impl TemplateMetaExtensions {
    /// Insert a value. Inserting the same type again replaces the previous value.
    pub fn insert<T: Clone + Send + Sync + 'static>(&mut self, value: T) -> Option<T> {
        self.values.insert(value)
    }

    /// Return a previously inserted value.
    pub fn get<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.values.get::<T>()
    }
}

impl fmt::Debug for TemplateMetaExtensions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TemplateMetaExtensions")
            .finish_non_exhaustive()
    }
}

/// A global contributor to [`TemplateMeta`].
///
/// Providers are registered through [`AppRegistration`](crate::app::AppRegistration)
/// and run for every request that extracts `TemplateMeta`, regardless of which
/// app owns the route. Use a provider for data that should be available to all
/// templates; use a route layer for data scoped to one app's routes.
#[async_trait::async_trait]
pub trait TemplateMetaProvider: Send + Sync {
    /// Add values to the template metadata for this request.
    ///
    /// Providers run in registration order. Later providers can replace values
    /// inserted by earlier providers of the same type.
    async fn contribute(
        &self,
        state: &AppState,
        parts: &Parts,
        extensions: &mut TemplateMetaExtensions,
    );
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
    /// URL prefix used for this language, if the request is localized.
    pub url_prefix: Option<String>,
    /// Whether this request was routed through a language-prefixed branch.
    pub url_localized: bool,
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
    /// Named routes registered for this host.
    pub urls: Arc<UrlRegistry>,
    pub(crate) language_urls: Arc<LanguageUrlCatalog>,
    /// The session
    pub session: Session,
    /// messages from the session for the current request, added here to be available in templates
    pub messages: Option<Vec<Message>>,
    extensions: TemplateMetaExtensions,
    l10n: L10nFormatter,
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
        url_prefix: None,
        url_localized: false,
        path: "/".to_owned(),
        site_name: "Test".to_owned(),
        debug: false,
        supported_languages: vec![],
        parsed_lang: "en-US".parse(),
        translation_context: None,
        user: None,
        urls: Arc::new(UrlRegistry::default()),
        language_urls: Arc::new(LanguageUrlCatalog::default()),
        session: Session::new(None, Arc::new(MemoryStore::default()), None),
        messages: None,
        extensions: TemplateMetaExtensions::default(),
        l10n: L10nFormatter::new("en-US", "ltr"),
    }
}

impl TemplateMeta {
    /// Return a value contributed by a [`TemplateMetaProvider`] or by request
    /// middleware.
    pub fn extension<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.extensions.get::<T>()
    }

    /// Return the locale-aware formatter for this request's language.
    ///
    /// The formatter uses the same negotiated language as [`TemplateMeta::fluent`]
    /// and formats dates, times, and numbers with CLDR data compiled into the
    /// binary. The [`l10n`](crate::l10n) Askama filters call this method.
    ///
    /// # Example
    ///
    /// In an Askama template:
    /// ```html
    /// <time>{{ post.published_at | l10n::datetime }}</time>
    /// <span>{{ post.view_count | l10n::number }}</span>
    /// ```
    pub fn l10n(&self) -> &crate::l10n::Formatter {
        &self.l10n
    }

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

    /// Reverse a named route for this request's language.
    pub fn reverse(&self, name: &str, args: UrlArgs) -> Result<Url, ReverseError> {
        self.urls
            .reverse_with_prefix(name, args, self.url_prefix.as_deref())
    }

    /// Reverse a named route for this request's language and append query
    /// parameters.
    pub fn reverse_with_query(
        &self,
        name: &str,
        args: UrlArgs,
        query: UrlArgs,
    ) -> Result<Url, ReverseError> {
        self.urls
            .reverse_with_query_and_prefix(name, args, query, self.url_prefix.as_deref())
    }

    /// Reverse a named route explicitly in another configured language.
    ///
    /// This fails when language URL prefixes are disabled. In `optional` mode
    /// the default language resolves to its unprefixed canonical URL.
    pub fn reverse_for_language(
        &self,
        language: &str,
        name: &str,
        args: UrlArgs,
    ) -> Result<Url, ReverseError> {
        let prefix = self.language_prefix(language)?;
        self.urls.reverse_with_prefix(name, args, prefix)
    }

    /// Reverse a named route explicitly in another configured language and
    /// append query parameters.
    pub fn reverse_with_query_for_language(
        &self,
        language: &str,
        name: &str,
        args: UrlArgs,
        query: UrlArgs,
    ) -> Result<Url, ReverseError> {
        let prefix = self.language_prefix(language)?;
        self.urls
            .reverse_with_query_and_prefix(name, args, query, prefix)
    }

    fn language_prefix(&self, language: &str) -> Result<Option<&str>, ReverseError> {
        if !self.language_urls.uses_url_prefixes() {
            return Err(ReverseError::LanguageUrlsDisabled);
        }
        let language = self
            .language_urls
            .resolve(language)
            .ok_or_else(|| ReverseError::UnsupportedLanguage(language.to_owned()))?;
        Ok(self.language_urls.prefix_for_url(language.code()))
    }

    /// Prefix a local path with this request's language prefix.
    ///
    /// Framework paths and calls made outside a localized route are returned
    /// unchanged. Named routes should prefer [`TemplateMeta::reverse`].
    pub fn localized_path(&self, path: &str) -> String {
        if !path.starts_with('/') {
            return path.to_owned();
        }
        crate::urls::apply_language_prefix(path, self.url_prefix.as_deref())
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
        let translation_context = parts.extensions.get::<AppTranslationContext>().cloned();

        let mut extensions = parts
            .extensions
            .get::<TemplateMetaExtensions>()
            .cloned()
            .unwrap_or_default();
        if let Some(context) = parts.extensions.get::<I18nContext>() {
            extensions.insert(context.clone());
        }
        for provider in app_state.template_meta_providers.iter() {
            provider
                .contribute(&app_state, parts, &mut extensions)
                .await;
        }
        let i18n = extensions.get::<I18nContext>().cloned().unwrap_or_else(|| {
            resolve_i18n_context(
                &app_state.settings.i18n,
                &app_state.supported_languages,
                &parts.headers,
            )
        });
        let language = i18n.language;
        let direction = i18n.direction;
        let url_prefix = i18n.url_prefix.clone();
        let url_localized = i18n.url_localized;
        let l10n = L10nFormatter::new(&language, &direction);
        let parsed_lang = language.parse::<LanguageIdentifier>();
        let user = parts
            .extensions
            .get::<Option<TemplateUser>>()
            .cloned()
            .unwrap_or(None);
        let Extension(session) = parts
            .extract::<Extension<Session>>()
            .await
            .map_err(|_| (StatusCode::BAD_REQUEST, "Error extracting session"))?;

        let messages = get_messages(&session).await;
        let supported_languages = i18n
            .supported_languages
            .iter()
            .map(|code| {
                let url = if url_localized {
                    app_state.language_urls.path_for_language(&path, code)
                } else {
                    app_state
                        .urls
                        .reverse_with_query(
                            "i18n:set_language",
                            UrlArgs::new(),
                            UrlArgs::new()
                                .insert("language", code)
                                .insert("next", &path),
                        )
                        .map(Url::into_string)
                        .unwrap_or_else(|_| {
                            format!(
                                "/i18n/language?language={}&next={}",
                                encode_query_value(code),
                                encode_query_value(&path)
                            )
                        })
                };
                LanguageOption {
                    code: code.clone(),
                    name: language_display_name(translation_context.as_ref(), code),
                    current: code == &language,
                    url,
                }
            })
            .collect();

        parts.extensions.insert(extensions.clone());

        Ok(Self {
            language,
            direction,
            url_prefix,
            url_localized,
            path,
            site_name: app_state.settings.application.site_name,
            debug: app_state.settings.application.debug,
            supported_languages,
            parsed_lang,
            translation_context,
            user,
            urls: Arc::clone(&app_state.urls),
            language_urls: Arc::clone(&app_state.language_urls),
            session,
            messages,
            extensions,
            l10n,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::TemplateMetaExtensions;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Contributor(String);

    #[test]
    fn extensions_are_stored_by_type_and_replaced() {
        let mut extensions = TemplateMetaExtensions::default();
        extensions.insert(Contributor("first".to_owned()));
        assert_eq!(
            extensions.get::<Contributor>(),
            Some(&Contributor("first".to_owned()))
        );

        extensions.insert(Contributor("second".to_owned()));
        assert_eq!(
            extensions.get::<Contributor>(),
            Some(&Contributor("second".to_owned()))
        );
    }
}
