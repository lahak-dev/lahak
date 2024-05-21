use axum_login::AuthUser;
use deadpool_postgres::{GenericClient, Pool};
use djangohashers::make_password;
use lahak_derive::FromRow;
use time::OffsetDateTime;
use tokio_postgres::error::SqlState;
use uuid::Uuid;
use validator::Validate;

use super::{errors::CreateUserError, forms::NewUserForm};

#[derive(Clone, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub full_name: Option<String>,
    pub password_hash: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
    pub is_email_confirmed: bool,
    pub properties: serde_json::Value,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

impl User {
    /// Validate and saves the user in the db.
    pub async fn create_from_form(
        pool: &Pool,
        create_form: &NewUserForm,
    ) -> Result<(), CreateUserError> {
        create_form.validate()?;

        User::create(
            pool,
            &create_form.username,
            &create_form.email,
            &create_form.password,
            create_form.is_admin,
            create_form.is_superuser,
            true,
        )
        .await
    }

    pub async fn create(
        pool: &Pool,
        username: &str,
        email: &str,
        password: &str,
        is_admin: bool,
        is_superuser: bool,
        is_active: bool,
    ) -> Result<(), CreateUserError> {
        let client = pool.get().await?;

        client.execute(
            r#"INSERT INTO users (username, email, password_hash, is_admin, is_superuser, is_active)
            VALUES ($1, $2, $3, $4, $5, $6)"#,
            &[&username,
            &email,
            &make_password(password),
            &is_admin,
            &is_superuser,
            &is_active]
        )
        .await
        .map_err(|e| {
            if e.code() == Some(&SqlState::UNIQUE_VIOLATION) {
                return CreateUserError::AlreadyExists;
            }
            e.into()
        })?;

        Ok(())
    }
}

// Implement `Debug` manually to avoid accidentally logging the
// password hash.
impl std::fmt::Debug for User {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("User")
            .field("id", &self.id)
            .field("email", &self.email)
            .field("username", &self.username)
            .field("full_name", &self.full_name)
            .field("password_hash", &"[redacted]")
            .field("is_admin", &self.is_admin)
            .field("is_superuser", &self.is_superuser)
            .field("is_active", &self.is_active)
            .field("is_email_confirmed", &self.is_email_confirmed)
            .field("properties", &self.properties)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

impl AuthUser for User {
    type Id = Uuid;

    fn id(&self) -> Self::Id {
        self.id
    }

    fn session_auth_hash(&self) -> &[u8] {
        self.password_hash.as_bytes()
    }
}
