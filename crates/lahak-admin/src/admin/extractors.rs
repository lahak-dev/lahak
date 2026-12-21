use std::marker::PhantomData;

use axum::body::Body;
use axum::extract::{FromRef, FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use lahak_core::admin::{audit_admin_denied, AdminActor, AdminAuthorizer, AdminPermission};
use lahak_core::extractors::CsrfProtectedForm;
use lahak_core::forms::CsrfProtected;
use serde::de::DeserializeOwned;
use std::sync::Arc;
use url::form_urlencoded;

use lahak_core::state::AppState;

use super::module::AdminCrudModule;

/// Which submit button was pressed on an admin model form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SaveAction {
    /// Save and return to the next/list page.
    #[default]
    Save,
    /// Save and return to the object's edit page.
    Continue,
    /// Save and open the add page again.
    AddAnother,
}

impl SaveAction {
    fn from_raw_form(raw: &[u8]) -> Self {
        let mut action = Self::Save;
        for (key, _) in form_urlencoded::parse(raw) {
            match key.as_ref() {
                "_continue" => return Self::Continue,
                "_addanother" => return Self::AddAnother,
                "_save" => action = Self::Save,
                _ => {}
            }
        }
        action
    }
}

/// Submitted admin form together with the pressed save button.
pub struct AdminFormSubmission<T> {
    /// Deserialized form values.
    pub form: T,
    /// Save action selected by the submit button.
    pub action: SaveAction,
}

impl<S, T> FromRequest<S> for AdminFormSubmission<T>
where
    S: Send + Sync,
    AppState: FromRef<S>,
    T: CsrfProtected + DeserializeOwned + Send + 'static,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let limit = AppState::from_ref(state)
            .settings
            .application
            .max_request_body_bytes;
        let (parts, body) = req.into_parts();
        let raw = axum::body::to_bytes(body, limit)
            .await
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE.into_response())?;
        let action = SaveAction::from_raw_form(&raw);
        let request = Request::from_parts(parts, Body::from(raw));
        let CsrfProtectedForm(form) = CsrfProtectedForm::<T>::from_request(request, state).await?;
        Ok(Self { form, action })
    }
}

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
pub struct AdminAddAccess<M: AdminCrudModule> {
    /// Whether the current actor may also change items.
    pub can_change: bool,
    _module: PhantomData<M>,
}

impl<S, M> FromRequestParts<S> for AdminAddAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminPermission::Add).await?;
        let app_state = AppState::from_ref(state);
        let authorizer = parts
            .extensions
            .get::<Arc<dyn AdminAuthorizer>>()
            .cloned()
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
        let can_change = M::supports_change()
            && authorizer
                .is_allowed(
                    parts,
                    &app_state,
                    M::META.model_name,
                    AdminPermission::Change,
                )
                .await;
        Ok(Self {
            can_change,
            _module: PhantomData,
        })
    }
}

/// Extractor requiring change permission for an admin module.
pub struct AdminChangeAccess<M: AdminCrudModule> {
    /// Whether the current actor may also add items.
    pub can_add: bool,
    _module: PhantomData<M>,
}

impl<S, M> FromRequestParts<S> for AdminChangeAccess<M>
where
    AppState: FromRef<S>,
    S: Send + Sync,
    M: AdminCrudModule,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        require_perm::<S, M>(parts, state, AdminPermission::Change).await?;
        let app_state = AppState::from_ref(state);
        let authorizer = parts
            .extensions
            .get::<Arc<dyn AdminAuthorizer>>()
            .cloned()
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
        let can_add = authorizer
            .is_allowed(parts, &app_state, M::META.model_name, AdminPermission::Add)
            .await;
        Ok(Self {
            can_add,
            _module: PhantomData,
        })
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
