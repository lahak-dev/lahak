use super::i18n::LOCALES;
use super::state::AppState;

use axum::{
    async_trait,
    extract::{FromRef, FromRequestParts},
    http::{request::Parts, StatusCode},
    RequestPartsExt,
};
use fluent_templates::Loader;
use unic_langid::{LanguageIdentifier, LanguageIdentifierError};

#[derive(Debug)]
pub struct TemplateMeta {
    pub language: String,
    pub direction: String,
    pub site_name: String,
    pub debug: bool,
    parsed_lang: Result<LanguageIdentifier, LanguageIdentifierError>,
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
}

#[async_trait]
impl<S> FromRequestParts<S> for TemplateMeta
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = (StatusCode, &'static str);

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extract_with_state::<AppState, _>(state)
            .await
            .map(|s| {
                let lang = s.settings.application.language;
                let parsed_lang = lang.parse::<LanguageIdentifier>();
                Self {
                    language: lang,
                    direction: s.settings.application.direction,
                    site_name: s.settings.application.site_name,
                    debug: s.settings.application.debug,
                    parsed_lang,
                }
            })
            .map_err(|_| (StatusCode::BAD_REQUEST, "`User-Agent` header is missing"))
    }
}
