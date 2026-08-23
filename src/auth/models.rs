use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use axum_login::AuthUser;
use djangohashers::make_password;
use educe::Educe;
use serde::Serialize;
use sqlx::postgres::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;
use validator::Validate;

use super::errors::{CreateUserError, LoginError};
use super::forms::NewUserForm;

#[derive(Educe, Clone, sqlx::FromRow)]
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
    #[sqlx(skip)]
    pub permissions: Arc<Mutex<Option<HashSet<Permission>>>>,
}

impl User {
    /// Validate and saves the user in the db.
    pub async fn create_from_form(
        pool: &PgPool,
        create_form: &NewUserForm,
    ) -> Result<Self, CreateUserError> {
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

    const fn fields_to_select() -> &'static str {
        "id, email, username, full_name, password_hash, is_admin, is_superuser,
         is_active, is_email_confirmed, properties, created_at, updated_at"
    }

    pub async fn create(
        pool: &PgPool,
        username: &str,
        email: &str,
        password: &str,
        is_admin: bool,
        is_superuser: bool,
        is_active: bool,
    ) -> Result<Self, CreateUserError> {
        let query = format!(
            r#"
            INSERT INTO users (username, email, password_hash, is_admin, is_superuser, is_active)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING {}
            "#,
            User::fields_to_select(),
        );
        let user = sqlx::query_as(&query)
            .bind(username)
            .bind(email)
            .bind(make_password(password))
            .bind(is_admin)
            .bind(is_superuser)
            .bind(is_active)
            .fetch_one(pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(e) if e.kind() == sqlx::error::ErrorKind::UniqueViolation => {
                    CreateUserError::AlreadyExists
                }
                _ => e.into(),
            })?;

        Ok(user)
    }

    pub async fn update(
        pool: &PgPool,
        user_id: Uuid,
        username: &str,
        email: &str,
        is_admin: bool,
        is_superuser: bool,
        is_active: bool,
    ) -> Result<Self, CreateUserError> {
        let query = format!(
            r#"
            UPDATE users 
            SET
                username = $1, 
                email = $2,
                is_admin = $3,
                is_superuser = $4,
                is_active = $5
            WHERE id = $6
            RETURNING {}
            "#,
            User::fields_to_select(),
        );
        let user = sqlx::query_as(&query)
            .bind(username)
            .bind(email)
            .bind(is_admin)
            .bind(is_superuser)
            .bind(is_active)
            .bind(user_id)
            .fetch_one(pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(e) if e.kind() == sqlx::error::ErrorKind::UniqueViolation => {
                    CreateUserError::AlreadyExists
                }
                _ => e.into(),
            })?;

        Ok(user)
    }

    pub async fn set_password(
        pool: &PgPool,
        user_id: Uuid,
        password: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
            .bind(make_password(password))
            .bind(user_id)
            .execute(pool)
            .await
            .map(|_| ())
    }

    /// Get the permissions directly assigned to the user
    pub async fn get_user_permissions(
        &self,
        pool: &PgPool,
    ) -> Result<HashSet<Permission>, LoginError> {
        let permissions: HashSet<Permission> = sqlx::query_as(
            r#"
                SELECT DISTINCT permissions.name
                FROM users
                JOIN user_permissions on user_permissions.user_id = users.id
                JOIN permissions ON user_permissions.permission_id = permissions.id
                WHERE users.id = $1
                "#,
        )
        .bind(self.id)
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

        Ok(permissions)
    }

    /// Get the permissions for the user's groups.
    pub async fn get_group_permissions(
        &self,
        pool: &PgPool,
    ) -> Result<HashSet<Permission>, LoginError> {
        let permissions: HashSet<Permission> = sqlx::query_as(
            r#"
                SELECT DISTINCT permissions.name
                FROM users
                JOIN users_groups ON users.id = users_groups.user_id
                JOIN groups_permissions ON users_groups.group_id = groups_permissions.group_id
                JOIN permissions ON groups_permissions.permission_id = permissions.id
                WHERE users.id = $1
                "#,
        )
        .bind(self.id)
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect();

        Ok(permissions)
    }

    /// Adds permissions directly assigned to the user
    pub async fn add_permissions(
        &self,
        pool: &PgPool,
        permissions: &[Permission],
    ) -> Result<u64, LoginError> {
        let permissions_names = permissions.iter().map(|p| &p.name).collect::<Vec<_>>();

        sqlx::query(
            r#"
            INSERT INTO user_permissions (user_id, permission_id)
            SELECT $1, permissions.id
            FROM permissions
            WHERE permissions.name = ANY($2)
            ON CONFLICT (user_id, permission_id) DO NOTHING
            "#,
        )
        .bind(self.id)
        .bind(&permissions_names)
        .execute(pool)
        .await
        .map(|result| result.rows_affected())
        .map_err(Into::into)
    }

    /// Get all permissions for the user. Implemented on the user to avoid
    /// re-reading permissions from the auth backend for each check, as it's stores them in the struct.
    pub async fn get_all_permissions(
        &self,
        pool: &PgPool,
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

    pub async fn has_perm(&self, pool: &PgPool, perm: &Permission) -> Result<bool, LoginError> {
        Ok(self.is_superuser || self.get_all_permissions(pool).await?.contains(perm))
    }

    pub async fn has_any_model_perm(
        &self,
        pool: &PgPool,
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

#[derive(Debug, sqlx::FromRow, Clone, Eq, PartialEq, Hash)]
pub struct Permission {
    pub name: String,
}

impl From<String> for Permission {
    fn from(name: String) -> Self {
        Self { name }
    }
}

impl From<&str> for Permission {
    fn from(name: &str) -> Self {
        Self {
            name: name.to_owned(),
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct UserInAdminList {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct GroupInAdminList {
    pub id: Uuid,
    pub name: String,
}
