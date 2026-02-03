use std::sync::Arc;

use axum::extract::{FromRef, FromRequestParts, OriginalUri};
use axum::http::request::Parts;
use axum::http::StatusCode;

use crate::auth::backend::AuthSession;
use crate::core::state::AppState;

use super::access::AdminAccessPerm;
use super::module::AdminModule;

async fn extract_admin_module<S>(
    parts: &mut Parts,
    state: &S,
) -> Result<Arc<dyn AdminModule>, StatusCode>
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    let app_state = AppState::from_ref(state);
    let path = if let Some(original_path) = parts.extensions.get::<OriginalUri>() {
        original_path.path()
    } else {
        parts.uri.path()
    };
    let path = path
        .strip_prefix(&app_state.settings.application.admin_url)
        .ok_or(StatusCode::NOT_FOUND)?;
    let module_name = path
        .split('/')
        .find(|x| !x.is_empty())
        .ok_or(StatusCode::NOT_FOUND)?;
    let module = {
        let admin_modules = app_state.registry.admin_modules.read().unwrap();
        admin_modules.get(module_name).cloned()
    };
    module.ok_or(StatusCode::NOT_FOUND)
}

async fn require_perm<S>(
    parts: &mut Parts,
    state: &S,
    perm: AdminAccessPerm,
) -> Result<Arc<dyn AdminModule>, StatusCode>
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    let module = extract_admin_module(parts, state).await?;
    let auth_session = AuthSession::from_request_parts(parts, state)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let app_state = AppState::from_ref(state);
    if perm
        .is_valid_for(
            auth_session.user.as_ref(),
            &app_state.db_pool,
            module.meta().model_name,
        )
        .await
    {
        Ok(module)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

/// Extractor for the admin module, used in admin routes.
pub struct AdminModuleExtractor(pub Arc<dyn AdminModule>);

impl<S> FromRequestParts<S> for AdminModuleExtractor
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        extract_admin_module(parts, state)
            .await
            .map(AdminModuleExtractor)
    }
}

/// Admin list access: requires view permission; includes whether the user can add.
pub struct AdminListAccess {
    pub module: Arc<dyn AdminModule>,
    pub can_add: bool,
}

impl<S> FromRequestParts<S> for AdminListAccess
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let module = extract_admin_module(parts, state).await?;
        let auth_session = AuthSession::from_request_parts(parts, state)
            .await
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let app_state = AppState::from_ref(state);
        let model_name = module.meta().model_name;
        if !AdminAccessPerm::Any
            .is_valid_for(auth_session.user.as_ref(), &app_state.db_pool, model_name)
            .await
        {
            return Err(StatusCode::FORBIDDEN);
        }
        let can_add = AdminAccessPerm::Add
            .is_valid_for(auth_session.user.as_ref(), &app_state.db_pool, model_name)
            .await;
        Ok(Self { module, can_add })
    }
}

/// Requires add permission for the admin module in the URL.
pub struct AdminAddAccess(pub Arc<dyn AdminModule>);

impl<S> FromRequestParts<S> for AdminAddAccess
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm(parts, state, AdminAccessPerm::Add)
            .await
            .map(AdminAddAccess)
    }
}

/// Requires change permission for the admin module in the URL.
pub struct AdminChangeAccess(pub Arc<dyn AdminModule>);

impl<S> FromRequestParts<S> for AdminChangeAccess
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm(parts, state, AdminAccessPerm::Change)
            .await
            .map(AdminChangeAccess)
    }
}

/// Requires delete permission for the admin module in the URL.
pub struct AdminDeleteAccess(pub Arc<dyn AdminModule>);

impl<S> FromRequestParts<S> for AdminDeleteAccess
where
    AppState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm(parts, state, AdminAccessPerm::Delete)
            .await
            .map(AdminDeleteAccess)
    }
}
