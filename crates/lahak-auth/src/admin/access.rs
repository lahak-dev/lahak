use std::sync::Arc;

use axum::{
    extract::{FromRequestParts, OriginalUri, Request, State},
    http::request::Parts,
    middleware::Next,
    response::{IntoResponse, Response},
};
use lahak_core::{
    admin::{AdminActor, AdminAuthorizer, AdminPermission},
    state::AppState,
    urls::UrlRegistry,
};

use crate::{models::Permission, session::AuthSession};

/// Predicate used by the host to protect the mounted admin site.
pub async fn can_connect_to_admin(auth_session: AuthSession) -> bool {
    auth_session
        .user
        .map(|user| user.is_superuser || user.is_admin)
        .unwrap_or(false)
}

/// Middleware that redirects unauthenticated or unauthorized users to the
/// login page.
pub async fn admin_guard(
    State(urls): State<Arc<UrlRegistry>>,
    auth_session: AuthSession,
    mut request: Request,
    next: Next,
) -> Response {
    let actor = AdminActor {
        user_id: auth_session.user.as_ref().map(|user| user.id),
        is_admin: auth_session.user.as_ref().is_some_and(|user| user.is_admin),
        is_superuser: auth_session
            .user
            .as_ref()
            .is_some_and(|user| user.is_superuser),
    };

    if can_connect_to_admin(auth_session).await {
        request.extensions_mut().insert(actor);
        next.run(request).await
    } else {
        let original_uri = request
            .extensions()
            .get::<OriginalUri>()
            .map(|uri| uri.0.clone())
            .unwrap_or_else(|| request.uri().clone());
        let next = original_uri
            .path_and_query()
            .map(|path| path.as_str())
            .unwrap_or("/");
        crate::routes::create_redirect_for_login_to(&urls, next).into_response()
    }
}

/// Admin authorizer backed by the authenticated user's permission set.
#[derive(Clone, Copy, Default)]
pub struct AuthAdminAuthorizer;

#[async_trait::async_trait]
impl AdminAuthorizer for AuthAdminAuthorizer {
    async fn is_allowed(
        &self,
        parts: &mut Parts,
        state: &AppState,
        model_name: &str,
        permission: AdminPermission,
    ) -> bool {
        let Ok(auth_session) = AuthSession::from_request_parts(parts, state).await else {
            return false;
        };
        let Some(user) = auth_session.user.as_ref() else {
            return false;
        };
        if user.is_superuser {
            return true;
        }
        if !user.is_admin {
            return false;
        }

        match permission {
            AdminPermission::Any => auth_session
                .has_any_model_perm(model_name)
                .await
                .unwrap_or(false),
            AdminPermission::Add => check_perm(&auth_session, model_name, "add").await,
            AdminPermission::Change => check_perm(&auth_session, model_name, "change").await,
            AdminPermission::Delete => check_perm(&auth_session, model_name, "delete").await,
            AdminPermission::View => check_perm(&auth_session, model_name, "view").await,
        }
    }
}

async fn check_perm(auth_session: &AuthSession, model_name: &str, action: &str) -> bool {
    auth_session
        .has_perm(&Permission::from(format!("{model_name}_{action}")))
        .await
        .unwrap_or(false)
}
