use std::collections::HashSet;

use async_trait::async_trait;
use axum_login::{AuthnBackend, AuthzBackend, UserId};
use djangohashers::check_password_tolerant;
use sqlx::PgPool;
use tracing::instrument;

use super::{errors::LoginError, forms::LoginForm, models::Permission, models::User};

#[derive(Debug, Clone)]
pub struct Backend {
    pool: PgPool,
}

impl Backend {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait()]
impl AuthnBackend for Backend {
    type User = User;
    type Credentials = LoginForm;
    type Error = LoginError;

    #[instrument()]
    async fn authenticate(
        &self,
        creds: Self::Credentials,
    ) -> Result<Option<Self::User>, Self::Error> {
        let opt_user: Option<Self::User> =
            sqlx::query_as("SELECT * FROM users WHERE username = $1")
                .bind(&creds.username)
                .fetch_optional(&self.pool)
                .await?;

        if let Some(user) = opt_user {
            let pass_ok = check_password_tolerant(&creds.password, &user.password_hash);
            if !user.is_active {
                return Ok(None);
            }
            match pass_ok {
                true => Ok(Some(user)),
                false => Ok(None),
            }
        } else {
            // check password with some dummy hash
            // even if no user, to prevent timing attacks
            check_password_tolerant(
                &creds.password,
                "$argon2id$v=19$m=16,t=2,p=1$YXNmNXdldHdlcw$zdVZUjAT/XHTZjh6WLuSgA",
            );
            Ok(None)
        }
    }

    async fn get_user(&self, user_id: &UserId<Self>) -> Result<Option<Self::User>, Self::Error> {
        let user = sqlx::query_as("SELECT * FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;

        Ok(user)
    }
}

#[async_trait]
impl AuthzBackend for Backend {
    type Permission = Permission;

    async fn get_user_permissions(
        &self,
        user: &Self::User,
    ) -> Result<HashSet<Self::Permission>, Self::Error> {
        user.get_user_permissions(&self.pool).await
    }

    async fn get_group_permissions(
        &self,
        user: &Self::User,
    ) -> Result<HashSet<Self::Permission>, Self::Error> {
        user.get_group_permissions(&self.pool).await
    }

    async fn get_all_permissions(
        &self,
        user: &Self::User,
    ) -> Result<HashSet<Self::Permission>, Self::Error> {
        user.get_all_permissions(&self.pool).await
    }

    async fn has_perm(
        &self,
        user: &Self::User,
        perm: Self::Permission,
    ) -> Result<bool, Self::Error> {
        user.has_perm(&self.pool, &perm).await
    }
}

// We use a type alias for convenience.
//
// Note that we've supplied our concrete backend here.
pub type AuthSession = axum_login::AuthSession<Backend>;
