use std::marker::PhantomData;

use axum::extract::{FromRef, FromRequestParts};
use axum::http::request::Parts;
use axum::http::StatusCode;

use crate::auth::backend::AuthSession;
use crate::core::state::AppState;

use super::access::AdminAccessPerm;
use super::module::AdminModule;

async fn require_perm<S, M>(
    parts: &mut Parts,
    state: &S,
    perm: AdminAccessPerm,
) -> Result<(), StatusCode>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminModule,
{
    if matches!(perm, AdminAccessPerm::Change) && !M::supports_change() {
        return Err(StatusCode::FORBIDDEN);
    }
    let auth_session = AuthSession::from_request_parts(parts, state)
        .await
        .map_err(|_| StatusCode::UNAUTHORIZED)?;
    let app_state = AppState::from_ref(state);
    perm.require_for(
        auth_session.user.as_ref(),
        &app_state.db_pool,
        M::META.model_name,
    )
    .await
}

/// Admin list access: requires view permission; includes whether the user can add.
pub struct AdminListAccess<M: AdminModule> {
    pub can_add: bool,
    _module: PhantomData<M>,
}

impl<M: AdminModule> AdminListAccess<M> {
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
    M: AdminModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminAccessPerm::Any).await?;
        let auth_session = AuthSession::from_request_parts(parts, state)
            .await
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        let app_state = AppState::from_ref(state);
        let can_add = AdminAccessPerm::Add
            .is_valid_for(
                auth_session.user.as_ref(),
                &app_state.db_pool,
                M::META.model_name,
            )
            .await;
        Ok(Self::new(can_add))
    }
}

pub struct AdminAddAccess<M: AdminModule>(PhantomData<M>);

impl<S, M> FromRequestParts<S> for AdminAddAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminAccessPerm::Add)
            .await
            .map(|_| Self(PhantomData))
    }
}

pub struct AdminChangeAccess<M: AdminModule>(PhantomData<M>);

impl<S, M> FromRequestParts<S> for AdminChangeAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminAccessPerm::Change)
            .await
            .map(|_| Self(PhantomData))
    }
}

pub struct AdminDeleteAccess<M: AdminModule>(PhantomData<M>);

impl<S, M> FromRequestParts<S> for AdminDeleteAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminAccessPerm::Delete)
            .await
            .map(|_| Self(PhantomData))
    }
}
