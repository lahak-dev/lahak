use axum::response::IntoResponse;

/// Denotes errors during user creation.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("Failed fetching records")]
    DBError(#[from] sqlx::Error),
    #[error("Form error: {0}")]
    FormError(String),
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
