//! Admin app access helpers
use deadpool_postgres::Pool;

use crate::auth::{backend::AuthSession, models::Permission};

/// Used as the initial predicate for admin connection
pub async fn can_connect_to_admin(auth_sesssion: AuthSession) -> bool {
    if let Some(user) = auth_sesssion.user {
        return user.is_superuser || user.is_admin;
    }
    false
}

/// Does the user have any permission for the spcific admin module?
pub async fn can_connect_to_admin_module(
    auth_session: &AuthSession,
    pool: &Pool,
    module_name: &str,
) -> bool {
    AdminAccessPerm::Any
        .is_valid_for(auth_session, pool, module_name)
        .await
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
    pub async fn is_valid_for(
        &self,
        auth_session: &AuthSession,
        pool: &Pool,
        model_name: &str,
    ) -> bool {
        let user = auth_session.user.as_ref();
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
}
