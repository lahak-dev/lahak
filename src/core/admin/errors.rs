use axum::response::IntoResponse;

/// Denotes errors during user creation.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("Failed fetching records")]
    DBError(#[from] sqlx::Error),
    #[error("Form error: {0}")]
    FormError(String),
    #[error("Uuid error: {0}")]
    UUIDError(#[from] uuid::Error),
    #[error("Serde error: {0}")]
    JSONError(#[from] serde_json::Error),
}

impl IntoResponse for AdminError {
    fn into_response(self) -> axum::response::Response {
        (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            format!("Internal server error: {self}"),
        )
            .into_response()
    }
}
