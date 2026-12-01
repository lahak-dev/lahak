use djangohashers::make_password;
use educe::Educe;
use sqlx::postgres::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;
use validator::Validate;

use super::errors::CreateUserError;
use super::forms::NewUserForm;

/// A built-in Lahak user account.
#[derive(Educe, Clone, sqlx::FromRow)]
#[educe(Debug)]
pub struct User {
    /// Unique user identifier.
    pub id: Uuid,
    /// Email address.
    pub email: String,
    /// Login name.
    pub username: String,
    /// Given name.
    pub first_name: String,
    /// Family name.
    pub last_name: String,
    /// Django-compatible password hash.
    #[educe(Debug(ignore))]
    pub password_hash: String,
    /// Whether the user may enter the admin site.
    pub is_admin: bool,
    /// Whether the user has unrestricted admin access.
    pub is_superuser: bool,
    /// Whether the account may log in.
    pub is_active: bool,
    /// Whether the email address was confirmed.
    pub is_email_confirmed: bool,
    /// Application-defined profile data.
    pub properties: serde_json::Value,
    /// Time of the most recent successful login.
    pub last_login: Option<OffsetDateTime>,
    /// Account creation time.
    pub created_at: OffsetDateTime,
    /// Time of the most recent update.
    pub updated_at: OffsetDateTime,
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
        "id, email, username, first_name, last_name, password_hash, is_admin, is_superuser,
         is_active, is_email_confirmed, properties, last_login, created_at, updated_at"
    }

    /// Returns an active user by email address, ignoring case.
    pub async fn find_active_by_email(
        pool: &PgPool,
        email: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM lahak_users WHERE lower(email) = lower($1) AND is_active LIMIT 1",
        )
        .bind(email)
        .fetch_optional(pool)
        .await
    }

    /// Create a user with an already-hashed password.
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
            INSERT INTO lahak_users (username, email, password_hash, is_admin, is_superuser, is_active)
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING {}
            "#,
            User::fields_to_select(),
        );
        let user = sqlx::query_as(sqlx::AssertSqlSafe(query))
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

    /// Update a user's profile and permission flags.
    #[allow(clippy::too_many_arguments)]
    pub async fn update(
        pool: &PgPool,
        user_id: Uuid,
        username: &str,
        email: &str,
        first_name: &str,
        last_name: &str,
        is_admin: bool,
        is_superuser: bool,
        is_active: bool,
    ) -> Result<Self, CreateUserError> {
        let query = format!(
            r#"
            UPDATE lahak_users
            SET
                username = $1, 
                email = $2,
                first_name = $3,
                last_name = $4,
                is_admin = $5,
                is_superuser = $6,
                is_active = $7
            WHERE id = $8
            RETURNING {}
            "#,
            User::fields_to_select(),
        );
        let user = sqlx::query_as(sqlx::AssertSqlSafe(query))
            .bind(username)
            .bind(email)
            .bind(first_name)
            .bind(last_name)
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

    /// Set a new password and invalidate outstanding reset tokens.
    pub async fn set_password(
        pool: &PgPool,
        user_id: Uuid,
        password: &str,
    ) -> Result<(), sqlx::Error> {
        let mut transaction = pool.begin().await?;
        sqlx::query("UPDATE lahak_users SET password_hash = $1 WHERE id = $2")
            .bind(make_password(password))
            .bind(user_id)
            .execute(&mut *transaction)
            .await?;
        sqlx::query("DELETE FROM lahak_password_reset_tokens WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await
    }

    /// Records a successful login for the user.
    pub async fn record_login(pool: &PgPool, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE lahak_users SET last_login = now() WHERE id = $1")
            .bind(user_id)
            .execute(pool)
            .await
            .map(|_| ())
    }
}

impl User {
    /// The value stored in the session to invalidate it when the password
    /// changes.
    pub fn session_auth_hash(&self) -> &[u8] {
        self.password_hash.as_bytes()
    }
}

/// A model or custom permission.
#[derive(Debug, sqlx::FromRow, Clone, Eq, PartialEq, Hash)]
pub struct Permission {
    /// Permission identifier, such as `user_change`.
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
