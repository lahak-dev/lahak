use std::error::Error as StdError;

use validator::ValidationErrors;

/// Denotes errors during authentication and authorization.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// A custom authentication backend returned an error.
    #[error("Authentication backend error: {0}")]
    Backend(#[source] Box<dyn StdError + Send + Sync>),
    /// The database returned an error.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    /// The session store returned an error.
    #[error(transparent)]
    Session(#[from] tower_sessions::session::Error),
    /// The configured backend name is unknown.
    #[error("Unknown authentication backend `{0}`")]
    UnknownBackend(String),
    /// No authentication backend was selected.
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
    /// The new user failed validation.
    #[error("Failed to validate new user: {0}")]
    ValidationErrors(#[from] ValidationErrors),
    /// The database rejected the insert.
    #[error("Failed to create new user")]
    DBError(#[from] sqlx::Error),
    /// A user with the same username or email already exists.
    #[error("Username or email already exists")]
    AlreadyExists,
}
