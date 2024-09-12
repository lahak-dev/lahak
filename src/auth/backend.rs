use std::collections::HashSet;

use async_trait::async_trait;
use axum_login::{AuthnBackend, AuthzBackend, UserId};
use deadpool_postgres::{GenericClient, Pool};
use djangohashers::check_password_tolerant;
use tracing::instrument;

use super::{errors::LoginError, forms::LoginForm, models::Permission, models::User};

#[derive(Debug, Clone)]
pub struct Backend {
    pool: Pool,
}

impl Backend {
    pub fn new(pool: Pool) -> Self {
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
        let conn = self.pool.get().await?;
        let opt_user: Option<Self::User> = conn
            .query_opt(
                "SELECT * FROM users WHERE username = $1",
                &[&creds.username],
            )
            .await?
            .map(|row| row.into());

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
        let conn = self.pool.get().await?;
        let user = conn
            .query_opt("SELECT * FROM users WHERE id = $1", &[&user_id])
            .await?
            .map(|row| row.into());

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
        let conn = self.pool.get().await?;
        let permissions: HashSet<Self::Permission> = conn
            .query(
                r#"
                SELECT DISTINCT permissions.name
                FROM users
                JOIN user_permissions on user_permissions.user_id = users.id
                JOIN permissions ON user_permissions.permission_id = permissions.id
                WHERE users.id = $1
                "#,
                &[&user.id],
            )
            .await?
            .into_iter()
            .map(|row| row.into())
            .collect();

        Ok(permissions)
    }

    async fn get_group_permissions(
        &self,
        user: &Self::User,
    ) -> Result<HashSet<Self::Permission>, Self::Error> {
        let conn = self.pool.get().await?;
        let permissions: HashSet<Self::Permission> = conn
            .query(
                r#"
                SELECT DISTINCT permissions.name
                FROM users
                JOIN users_groups ON users.id = users_groups.user_id
                JOIN groups_permissions ON users_groups.group_id = groups_permissions.group_id
                JOIN permissions ON groups_permissions.permission_id = permissions.id
                WHERE users.id = $1
                "#,
                &[&user.id],
            )
            .await?
            .into_iter()
            .map(|row| row.into())
            .collect();

        Ok(permissions)
    }

    async fn has_perm(
        &self,
        user: &Self::User,
        perm: Self::Permission,
    ) -> Result<bool, Self::Error> {
        if user.is_superuser {
            return Ok(true);
        }
        Ok(self.get_all_permissions(user).await?.contains(&perm))
    }
}

// We use a type alias for convenience.
//
// Note that we've supplied our concrete backend here.
pub type AuthSession = axum_login::AuthSession<Backend>;
