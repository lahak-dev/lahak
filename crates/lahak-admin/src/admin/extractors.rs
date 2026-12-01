use std::marker::PhantomData;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use axum::http::StatusCode;
use lahak_core::admin::{audit_admin_denied, AdminActor, AdminAuthorizer, AdminPermission};
use std::sync::Arc;

use lahak_core::state::AppState;

use super::module::AdminCrudModule;

fn audit_denied<M: AdminCrudModule>(parts: &Parts, perm: AdminPermission) {
    let actor = parts
        .extensions
        .get::<AdminActor>()
        .copied()
        .unwrap_or_default();
    audit_admin_denied(perm.audit_action(), M::META.model_name, None, actor);
}

async fn require_perm<S, M>(
    parts: &mut Parts,
    state: &S,
    perm: AdminPermission,
) -> Result<(), StatusCode>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    if matches!(perm, AdminPermission::Change) && !M::supports_change() {
        audit_denied::<M>(parts, perm);
        return Err(StatusCode::FORBIDDEN);
    }
    let app_state = AppState::from_ref(state);
    let authorizer = parts
        .extensions
        .get::<Arc<dyn AdminAuthorizer>>()
        .cloned()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    if authorizer
        .is_allowed(parts, &app_state, M::META.model_name, perm)
        .await
    {
        Ok(())
    } else {
        audit_denied::<M>(parts, perm);
        Err(StatusCode::FORBIDDEN)
    }
}

/// Admin list access: requires view permission; includes whether the user can add.
pub struct AdminListAccess<M: AdminCrudModule> {
    /// Whether the current actor may add items.
    pub can_add: bool,
    _module: PhantomData<M>,
}

impl<M: AdminCrudModule> AdminListAccess<M> {
    /// Create list access with the given add permission.
    pub fn new(can_add: bool) -> Self {
        Self {
            can_add,
            _module: PhantomData,
        }
    }
}

impl<S, M> FromRequestParts<S> for AdminListAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminPermission::View).await?;
        let app_state = AppState::from_ref(state);
        let authorizer = parts
            .extensions
            .get::<Arc<dyn AdminAuthorizer>>()
            .cloned()
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
        let can_add = authorizer
            .is_allowed(parts, &app_state, M::META.model_name, AdminPermission::Add)
            .await;
        Ok(Self::new(can_add))
    }
}

/// Access to an object's history: view or change permission, matching Django.
pub struct AdminHistoryAccess<M: AdminCrudModule>(PhantomData<M>);

impl<S, M> FromRequestParts<S> for AdminHistoryAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let authorizer = parts
            .extensions
            .get::<Arc<dyn AdminAuthorizer>>()
            .cloned()
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
        if authorizer
            .is_allowed(parts, &app_state, M::META.model_name, AdminPermission::View)
            .await
            || authorizer
                .is_allowed(
                    parts,
                    &app_state,
                    M::META.model_name,
                    AdminPermission::Change,
                )
                .await
        {
            Ok(Self(PhantomData))
        } else {
            audit_denied::<M>(parts, AdminPermission::View);
            Err(StatusCode::FORBIDDEN)
        }
    }
}

/// Extractor requiring add permission for an admin module.
pub struct AdminAddAccess<M: AdminCrudModule>(PhantomData<M>);

impl<S, M> FromRequestParts<S> for AdminAddAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminPermission::Add)
            .await
            .map(|_| Self(PhantomData))
    }
}

/// Extractor requiring change permission for an admin module.
pub struct AdminChangeAccess<M: AdminCrudModule>(PhantomData<M>);

impl<S, M> FromRequestParts<S> for AdminChangeAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminPermission::Change)
            .await
            .map(|_| Self(PhantomData))
    }
}

/// Extractor requiring delete permission for an admin module.
pub struct AdminDeleteAccess<M: AdminCrudModule>(PhantomData<M>);

impl<S, M> FromRequestParts<S> for AdminDeleteAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminPermission::Delete)
            .await
            .map(|_| Self(PhantomData))
    }
}
