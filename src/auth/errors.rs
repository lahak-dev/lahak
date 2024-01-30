use deadpool_postgres::PoolError;
use validator::ValidationErrors;

/// Denotes errors during user creation.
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
