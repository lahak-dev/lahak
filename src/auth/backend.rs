use async_trait::async_trait;
use axum_login::{AuthnBackend, UserId};
use deadpool_postgres::{GenericClient, Pool};
use djangohashers::check_password_tolerant;

use super::{errors::LoginError, forms::LoginForm, models::User};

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
                return Err(LoginError::DisabledAccount);
            }
            match pass_ok {
                true => Ok(Some(user)),
                false => Err(LoginError::InvalidCredentials),
            }
        } else {
            // check password with some dummy hash
            // even if no user, to prevent timing attacks
            check_password_tolerant(
                &creds.password,
                "$argon2id$v=19$m=16,t=2,p=1$YXNmNXdldHdlcw$zdVZUjAT/XHTZjh6WLuSgA",
            );
            Err(LoginError::InvalidCredentials)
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

// We use a type alias for convenience.
//
// Note that we've supplied our concrete backend here.
pub type AuthSession = axum_login::AuthSession<Backend>;
