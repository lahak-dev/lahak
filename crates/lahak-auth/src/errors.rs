use validator::ValidationErrors;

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

/// Denotes errors during Login
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("Failed fetching user")]
    DBError(#[from] sqlx::Error),
    #[error("Invalid username or password")]
    InvalidCredentials,
    #[error("Inactive account")]
    DisabledAccount,
}
