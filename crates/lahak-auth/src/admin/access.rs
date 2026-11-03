use axum::{extract::FromRequestParts, http::request::Parts};
use lahak_core::{
    admin::{AdminAuthorizer, AdminPermission},
    state::AppState,
};

use crate::{backend::AuthSession, models::Permission};

/// Predicate used by the host to protect the mounted admin site.
pub async fn can_connect_to_admin(auth_session: AuthSession) -> bool {
    auth_session
        .user
        .map(|user| user.is_superuser || user.is_admin)
        .unwrap_or(false)
}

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
            AdminPermission::Any => user
                .has_any_model_perm(&state.db_pool, model_name)
                .await
                .unwrap_or(false),
            AdminPermission::Add => check_perm(user, state, model_name, "add").await,
            AdminPermission::Change => check_perm(user, state, model_name, "change").await,
            AdminPermission::Delete => check_perm(user, state, model_name, "delete").await,
            AdminPermission::View => check_perm(user, state, model_name, "view").await,
        }
    }
}

async fn check_perm(
    user: &crate::models::User,
    state: &AppState,
    model_name: &str,
    action: &str,
) -> bool {
    user.has_perm(
        &state.db_pool,
        &Permission::from(format!("{model_name}_{action}")),
    )
    .await
    .unwrap_or(false)
}
