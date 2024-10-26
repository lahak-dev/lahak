use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use axum_login::AuthUser;
use deadpool_postgres::{GenericClient, Pool};
use djangohashers::make_password;
use educe::Educe;
use lahak_derive::FromRow;
use time::OffsetDateTime;
use tokio_postgres::error::SqlState;
use uuid::Uuid;
use validator::Validate;

use super::errors::{CreateUserError, LoginError};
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
    #[from_row(skip)]
    pub permissions: Arc<Mutex<Option<HashSet<Permission>>>>,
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

    pub async fn get_user_permissions(
        &self,
        pool: &Pool,
    ) -> Result<HashSet<Permission>, LoginError> {
        let conn = pool.get().await?;
        let permissions: HashSet<Permission> = conn
            .query(
                r#"
                SELECT DISTINCT permissions.name
                FROM users
                JOIN user_permissions on user_permissions.user_id = users.id
                JOIN permissions ON user_permissions.permission_id = permissions.id
                WHERE users.id = $1
                "#,
                &[&self.id],
            )
            .await?
            .into_iter()
            .map(|row| row.into())
            .collect();

        Ok(permissions)
    }

    pub async fn get_group_permissions(
        &self,
        pool: &Pool,
    ) -> Result<HashSet<Permission>, LoginError> {
        let conn = pool.get().await?;
        let permissions: HashSet<Permission> = conn
            .query(
                r#"
                SELECT DISTINCT permissions.name
                FROM users
                JOIN users_groups ON users.id = users_groups.user_id
                JOIN groups_permissions ON users_groups.group_id = groups_permissions.group_id
                JOIN permissions ON groups_permissions.permission_id = permissions.id
                WHERE users.id = $1
                "#,
                &[&self.id],
            )
            .await?
            .into_iter()
            .map(|row| row.into())
            .collect();

        Ok(permissions)
    }

    /// Get all permissions for the user. Implemented on the user to avoid
    /// re-reading permissions from the auth backend for each check, is it's stores them in the struct.
    pub async fn get_all_permissions(
        &self,
        pool: &Pool,
    ) -> Result<HashSet<Permission>, LoginError> {
        let permissions = {
            let guard = self.permissions.lock().unwrap();
            guard.clone()
        };
        let permissions = if let Some(permissions) = permissions {
            permissions
        } else {
            let mut permissions = self.get_user_permissions(pool).await?;
            permissions.extend(self.get_group_permissions(pool).await?);
            let mut permissions_mut = self.permissions.lock().unwrap();
            *permissions_mut = Some(permissions.clone());
            permissions
        };
        Ok(permissions.clone())
    }

    pub async fn has_perm(&self, pool: &Pool, perm: &Permission) -> Result<bool, LoginError> {
        Ok(self.is_superuser || self.get_all_permissions(pool).await?.contains(perm))
    }

    pub async fn has_any_model_perm(
        &self,
        pool: &Pool,
        model_name: &str,
    ) -> Result<bool, LoginError> {
        if self.is_superuser {
            return Ok(true);
        }
        let all_perms = self.get_all_permissions(pool).await?;
        let found_match = all_perms
            .iter()
            .any(|perm| perm.name.starts_with(model_name));
        Ok(found_match)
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

#[derive(Debug, FromRow, Clone, Eq, PartialEq, Hash)]
pub struct Permission {
    pub name: String,
}

impl From<String> for Permission {
    fn from(name: String) -> Self {
        Self { name }
    }
}
