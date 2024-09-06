use axum_login::AuthUser;
use deadpool_postgres::{GenericClient, Pool};
use djangohashers::make_password;
use educe::Educe;
use lahak_derive::FromRow;
use time::OffsetDateTime;
use tokio_postgres::error::SqlState;
use uuid::Uuid;
use validator::Validate;

use super::errors::{CreateUserError, PermissionError};
use super::forms::NewUserForm;

#[derive(Educe, Clone, FromRow)]
#[educe(Debug)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub full_name: Option<String>,
    #[educe(Debug(ignore))]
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
    ) -> Result<u64, CreateUserError> {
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
    ) -> Result<u64, CreateUserError> {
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
        })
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

#[derive(Debug)]
pub enum PermissionsOpts<'a> {
    /// Create default permissions for a specific model
    ///
    /// Assuming `Default`, for model `user`, this will create the permissions:
    /// - `user.add`
    /// - `user.change`
    /// - `user.delete`
    /// - `user.view`
    Default,
    /// Create default permissions + custom ones in the vec.
    ///
    /// Assuming `DefaultPlusCustom(vec!["can_ping", "can_pong"])` for model `user`,
    /// will create in addition to the default ones above:
    /// - `user.can_ping`
    /// - `user.can_pong`
    DefaultPlusCustom(Vec<&'a str>),
    /// Create just the custom permissions, without the default ones.
    ///
    /// Assuming `CustomOnly(vec!["can_ping", "can_pong"])` for model `user`,
    /// will create *only*:
    /// - `user.can_ping`
    /// - `user.can_pong`
    CustomOnly(Vec<&'a str>),
}

/// Represent a permission in the db
#[derive(Debug, FromRow)]
pub struct Permission {
    pub id: Uuid,
    pub name: String,
}
