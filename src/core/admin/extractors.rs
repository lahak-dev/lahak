use std::sync::Arc;

use axum::async_trait;
use axum::extract::{FromRef, FromRequestParts, OriginalUri};
use axum::http::request::Parts;

use crate::core::state::AppState;

use super::module::AdminModule;

/// Extractor for the admin module, used in admin routes.
pub struct AdminModuleExtractor(pub Arc<dyn AdminModule>);

#[async_trait]
impl<S> FromRequestParts<S> for AdminModuleExtractor
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = axum::http::StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let path = if let Some(original_path) = parts.extensions.get::<OriginalUri>() {
            original_path.path()
        } else {
            parts.uri.path()
        };
        tracing::info!("AAA {:?}, {:?}", &parts, path);
        let path = path
            .strip_prefix(&app_state.settings.application.admin_url)
            .ok_or(axum::http::StatusCode::NOT_FOUND)?;
        let module_name = path
            .split('/')
            .find(|x| !x.is_empty())
            .ok_or(axum::http::StatusCode::NOT_FOUND)?;
        let module = app_state
            .registry
            .admin_models
            .lock()
            .unwrap()
            .get(module_name)
            .ok_or(axum::http::StatusCode::NOT_FOUND)?
            .clone();
        Ok(AdminModuleExtractor(module))
    }
}
