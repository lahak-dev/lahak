use std::convert::Infallible;
use std::sync::Arc;

use super::configuration::Settings;
use super::extractors::TemplateMetaProvider;
use super::mail::{Mailer, Mailers};
use super::urls::UrlRegistry;
use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use sqlx::PgPool;
use unic_langid::LanguageIdentifier;

#[derive(Clone)]
pub struct AppState {
    pub settings: Settings,
    pub db_pool: PgPool,
    pub supported_languages: Arc<Vec<(String, LanguageIdentifier)>>,
    pub template_meta_providers: Arc<Vec<Arc<dyn TemplateMetaProvider>>>,
    pub mailers: Mailers,
    pub urls: Arc<UrlRegistry>,
}

impl FromRef<AppState> for Mailer {
    fn from_ref(state: &AppState) -> Self {
        state.mailers.default().clone()
    }
}

impl FromRef<AppState> for Mailers {
    fn from_ref(state: &AppState) -> Self {
        state.mailers.clone()
    }
}

impl AppState {
    pub fn supported_languages(settings: &Settings) -> Arc<Vec<(String, LanguageIdentifier)>> {
        Arc::new(
            settings
                .i18n
                .supported_languages
                .iter()
                .filter_map(|language| {
                    language
                        .parse::<LanguageIdentifier>()
                        .ok()
                        .map(|parsed| (language.clone(), parsed))
                })
                .collect(),
        )
    }
}

impl<S> FromRequestParts<S> for AppState
where
    Self: FromRef<S>, // <---- added this line
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(_parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::from_ref(state))
    }
}
