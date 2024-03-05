use std::collections::HashMap;

use crate::auth::{backend::AuthSession, models::User};

use super::i18n::LOCALES;
use super::state::AppState;

use axum::{
    async_trait,
    extract::{FromRef, FromRequestParts},
    http::{request::Parts, StatusCode},
    Extension, RequestPartsExt,
};
use fluent::{FluentArgs, FluentValue};
use fluent_templates::Loader;
use unic_langid::{LanguageIdentifier, LanguageIdentifierError};

#[derive(Debug)]
pub struct TemplateMeta {
    pub language: String,
    pub direction: String,
    pub site_name: String,
    pub debug: bool,
    parsed_lang: Result<LanguageIdentifier, LanguageIdentifierError>,
    pub user: Option<User>,
}

impl TemplateMeta {
    pub fn fluent(&self, text_id: &str) -> String {
        if let Err(_) = &self.parsed_lang {
            return text_id.to_owned();
        }
        // TODO handle cases where language could not be parsed
        let lang = &self.parsed_lang.as_ref().unwrap();

        LOCALES
            .lookup(&lang, text_id)
            .unwrap_or_else(|| text_id.to_owned())
    }

    pub fn fluent_with_args<'a>(&self, text_id: &'a str, args: &'a FluentArgs) -> String {
        if let Err(_) = &self.parsed_lang {
            return text_id.to_owned();
        }
        // TODO handle cases where language could not be parsed
        let lang = &self.parsed_lang.as_ref().unwrap();

        // This is ugly, as we convert to a HashMap for fluent-templats, which converts back to
        // FluentArgs
        let mut hash_args: HashMap<&str, FluentValue> = HashMap::new();
        args.iter().for_each(|(key, val)| {
            hash_args.insert(key, val.to_owned());
        });
        LOCALES
            .lookup_with_args(&lang, text_id, &hash_args)
            .unwrap_or_else(|| text_id.to_owned())
    }

    pub fn is_authenticated(&self) -> bool {
        self.user.is_some()
    }

    pub fn is_anonymous(&self) -> bool {
        self.user.is_none()
    }
}

#[async_trait]
impl<S> FromRequestParts<S> for TemplateMeta
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = (StatusCode, &'static str);

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let lang = app_state.settings.application.language;
        let parsed_lang = lang.parse::<LanguageIdentifier>();
        let Extension(session) = parts
            .extract::<Extension<AuthSession>>()
            .await
            .map_err(|_| (StatusCode::BAD_REQUEST, "`User-Agent` header is missing"))?;
        Ok(Self {
            language: lang,
            direction: app_state.settings.application.direction,
            site_name: app_state.settings.application.site_name,
            debug: app_state.settings.application.debug,
            parsed_lang,
            user: session.user,
        })
    }
}
