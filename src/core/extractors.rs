use super::state::AppState;
use axum::{
    async_trait,
    extract::{FromRef, FromRequestParts},
    http::{request::Parts, StatusCode},
    RequestPartsExt,
};

#[derive(Debug)]
pub struct TemplateMeta {
    pub language: String,
    pub direction: String,
    pub site_name: String,
    pub debug: bool,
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
                language: s.settings.application.language,
                direction: s.settings.application.direction,
                site_name: s.settings.application.site_name,
                debug: s.settings.application.debug,
            })
            .map_err(|_| (StatusCode::BAD_REQUEST, "`User-Agent` header is missing"))
    }
}
