use std::error::Error as StdError;

use validator::ValidationErrors;

/// Denotes errors during authentication and authorization.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("Authentication backend error: {0}")]
    Backend(#[source] Box<dyn StdError + Send + Sync>),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Session(#[from] tower_sessions::session::Error),
    #[error("Unknown authentication backend `{0}`")]
    UnknownBackend(String),
    #[error("No authentication backend was selected; authenticate first or use login_with")]
    NoBackendSelected,
}

impl AuthError {
    /// Wraps an error reported by a custom authentication backend.
    pub fn backend(error: impl StdError + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(error))
    }
}

/// Denotes errors during user creation.
#[derive(Debug, thiserror::Error)]
pub enum CreateUserError {
    #[error("Failed to validate new user: {0}")]
    ValidationErrors(#[from] ValidationErrors),
    #[error("Failed to create new user")]
    DBError(#[from] sqlx::Error),
    #[error("Username or email already exists")]
    AlreadyExists,
}
