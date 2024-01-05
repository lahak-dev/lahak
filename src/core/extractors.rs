use super::{configuration::settings::ApplicationSettings, state::AppState};
use axum::{
    async_trait,
    extract::{FromRef, FromRequestParts},
    http::{request::Parts, StatusCode},
    RequestPartsExt,
};

#[derive(Debug)]
pub struct TemplateMeta {
    pub application: ApplicationSettings,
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
            .map(|s| Self {
                application: s.settings.application,
            })
            .map_err(|_| (StatusCode::BAD_REQUEST, "`User-Agent` header is missing"))
    }
}
