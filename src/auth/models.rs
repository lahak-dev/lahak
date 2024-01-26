use deadpool_postgres::{GenericClient, Pool, PoolError};
use djangohashers::make_password;
use tokio_postgres::error::SqlState;
use uuid::Uuid;
use validator::{Validate, ValidationErrors};

/// Struct for validating and saving new users
#[derive(Debug, Validate)]
pub struct NewUser {
    #[validate(length(min = 3, max = 250))]
    username: String,
    #[validate(email)]
    email: String,
    #[validate(length(min = 4))]
    password: String,
    #[validate(must_match = "password", length(min = 4))]
    password_again: String,
    is_admin: bool,
    is_superuser: bool,
}

/// Denotes errors during user creation. Those can be mapping into [tera::Context] for handling
/// in the template, as it implements `Into<Context>`.
#[derive(Debug, thiserror::Error)]
pub enum CreateUserError {
    #[error("Failed to validate new user: {0}")]
    ValidationErrors(#[from] ValidationErrors),
    #[error("DB connection error")]
    ConnectionError(#[from] PoolError),
    #[error("Failed to create new user")]
    DBError(#[from] tokio_postgres::Error),
    #[error("Username or email already exists")]
    AlreadyExists,
}

impl NewUser {
    pub fn new<S: Into<String>>(
        username: S,
        email: S,
        password: S,
        password_again: S,
        is_admin: bool,
        is_superuser: bool,
    ) -> Self {
        let is_admin = is_admin || is_superuser;
        Self {
            username: username.into(),
            email: email.into(),
            password: password.into(),
            password_again: password_again.into(),
            is_admin,
            is_superuser,
        }
    }

    /// Validate and saves the user in the db.
    pub async fn save(&self, pool: &Pool) -> Result<(), CreateUserError> {
        self.validate()?;
        let uid = Uuid::new_v4();
        let client = pool.get().await?;

        client.execute(
            r#"INSERT INTO users (id, username, email, password_hash, is_admin, is_superuser, is_active)
            VALUES ($1, $2, $3, $4, $5, $6, true)"#,
            &[&uid,
            &self.username,
            &self.email,
            &make_password(&self.password),
            &self.is_admin,
            &self.is_superuser]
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
