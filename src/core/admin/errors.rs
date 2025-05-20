use axum::response::IntoResponse;
use deadpool_postgres::PoolError;

/// Denotes errors during user creation.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("DB connection error")]
    ConnectionError(#[from] PoolError),
    #[error("Failed fetching records")]
    DBError(#[from] tokio_postgres::Error),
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
