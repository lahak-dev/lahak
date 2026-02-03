use std::collections::HashMap;

use crate::auth::{backend::AuthSession, models::User};
use crate::core::messages::{get_messages, Message};

use super::i18n::LOCALES;
use super::state::AppState;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::{request::Parts, StatusCode};
use axum::{Extension, RequestPartsExt};
use fluent::FluentValue;
use fluent_templates::Loader;
use serde_json::Value as JsonValue;
use tower_sessions::Session;
use unic_langid::{LanguageIdentifier, LanguageIdentifierError};

/// Metadata for template rendering, including localization and user information.
///
/// This struct is extracted from Axum request parts and provides utilities for
/// internationalization (i18n) using Fluent templates, as well as authentication state.
#[derive(Debug)]
pub struct TemplateMeta {
    /// The language code (e.g., "en", "he")
    pub language: String,
    /// Text direction for the language (e.g., "ltr", "rtl")
    pub direction: String,
    /// The name of the site from application settings
    pub site_name: String,
    /// Whether debug mode is enabled
    pub debug: bool,
    /// Parsed language identifier for Fluent lookups
    parsed_lang: Result<LanguageIdentifier, LanguageIdentifierError>,
    /// The authenticated user, if any
    pub user: Option<User>,
    /// The session
    pub session: Session,
    /// messages from the session for the current request, added here to be available in templates
    pub messages: Option<Vec<Message>>,
}

impl TemplateMeta {
    /// Looks up a localized string by its text ID.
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

        LOCALES.lookup(lang, text_id)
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
    /// if the language could not be parsed.
    ///
    /// # Example
    ///
    /// In an Askama template:
    /// ```html
    /// <p>{{meta.fluent_with_args("hello-user", fluent_args!("name" => "Alice"))}}</p>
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
        if self.parsed_lang.is_err() {
            return text_id.to_owned();
        }
        let lang = self.parsed_lang.as_ref().unwrap();

        LOCALES.lookup_with_args(lang, text_id, &args)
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
        // TODO: choose the language based on some cookie or ACCEPT-LANGUAGE header
        let lang = app_state.settings.application.language;
        let parsed_lang = lang.parse::<LanguageIdentifier>();
        let Extension(auth_session) = parts
            .extract::<Extension<AuthSession>>()
            .await
            .map_err(|_| (StatusCode::BAD_REQUEST, "Error extracting session"))?;
        let Extension(session) = parts
            .extract::<Extension<Session>>()
            .await
            .map_err(|_| (StatusCode::BAD_REQUEST, "Error extracting session"))?;

        let messages = get_messages(&session).await;

        Ok(Self {
            language: lang,
            direction: app_state.settings.application.direction,
            site_name: app_state.settings.application.site_name,
            debug: app_state.settings.application.debug,
            parsed_lang,
            user: auth_session.user,
            session,
            messages,
        })
    }
}
