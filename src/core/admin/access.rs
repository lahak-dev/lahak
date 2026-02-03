//! Admin app access helpers
use axum::http::StatusCode;
use sqlx::PgPool;

use crate::auth::backend::AuthSession;
use crate::auth::models::{Permission, User};

/// Used as the initial predicate for admin connection
pub async fn can_connect_to_admin(auth_session: AuthSession) -> bool {
    auth_session
        .user
        .map(|user| user.is_superuser || user.is_admin)
        .unwrap_or(false)
}

/// Admin acccess perm checker
#[derive(Debug)]
pub enum AdminAccessPerm {
    /// Any permission for the AdminModule
    Any,
    /// Create permission for the AdminModule
    Add,
    /// Modify permission for the AdminModule
    Change,
    /// Delete permission for the AdminModule
    Delete,
    /// Read only permission for the AdminModule
    View,
}

impl AdminAccessPerm {
    /// Check admin access for a specific model and permission
    pub async fn is_valid_for(&self, user: Option<&User>, pool: &PgPool, model_name: &str) -> bool {
        if user.is_none() {
            return false;
        }
        let user = user.unwrap();
        if user.is_superuser {
            return true;
        }
        if !user.is_admin {
            return false;
        }

        let perm_check_result = match self {
            AdminAccessPerm::Any => user.has_any_model_perm(pool, model_name).await,
            AdminAccessPerm::Add => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_add")))
                    .await
            }
            AdminAccessPerm::Change => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_change")))
                    .await
            }
            AdminAccessPerm::Delete => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_delete")))
                    .await
            }
            AdminAccessPerm::View => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_view")))
                    .await
            }
        };
        perm_check_result.unwrap_or(false)
    }

    pub async fn require_for(
        &self,
        user: Option<&User>,
        pool: &PgPool,
        model_name: &str,
    ) -> Result<(), StatusCode> {
        if self.is_valid_for(user, pool, model_name).await {
            Ok(())
        } else {
            Err(StatusCode::FORBIDDEN)
        }
    }
}
