use std::convert::Infallible;
use std::sync::Arc;

use super::configuration::Settings;
use super::extractors::TemplateMetaProvider;
use super::i18n::LanguageUrlCatalog;
use super::mail::{Mailer, Mailers};
use super::urls::UrlRegistry;
use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use sqlx::PgPool;
use unic_langid::LanguageIdentifier;

/// Shared application state passed to handlers and middleware.
#[derive(Clone)]
pub struct AppState {
    /// Loaded configuration.
    pub settings: Settings,
    /// PostgreSQL connection pool.
    pub db_pool: PgPool,
    /// Parsed languages supported by the site.
    pub supported_languages: Arc<Vec<(String, LanguageIdentifier)>>,
    /// Canonical language URL segments and aliases.
    pub language_urls: Arc<LanguageUrlCatalog>,
    /// Global template metadata providers.
    pub template_meta_providers: Arc<Vec<Arc<dyn TemplateMetaProvider>>>,
    /// Configured email backends.
    pub mailers: Mailers,
    /// Named route registry.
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
    /// Parse the configured supported languages for request negotiation.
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
