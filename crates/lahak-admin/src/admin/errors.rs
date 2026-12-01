use axum::http::StatusCode;
use axum::response::IntoResponse;

/// Errors returned by admin module implementations.
///
/// The admin framework intentionally does not depend on a particular storage
/// backend. Modules map their own database, network, or parsing errors to these
/// variants.
#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    /// The requested object does not exist.
    #[error("Not found")]
    NotFound,
    /// The actor may not perform the operation.
    #[error("Forbidden: {0}")]
    Forbidden(String),
    /// The request contained an invalid value.
    #[error("Bad request: {0}")]
    BadRequest(String),
    /// The submitted form could not be processed.
    #[error("Form error: {0}")]
    FormError(String),
    /// An internal backend error occurred.
    #[error("Internal error: {0}")]
    Internal(String),
    /// A general application message.
    #[error("Error: {0}")]
    Message(String),
}

impl AdminError {
    /// Wrap a backend or application error as an internal failure.
    pub fn internal(error: impl std::fmt::Display) -> Self {
        Self::Internal(error.to_string())
    }

    /// Report an invalid identifier or other client-supplied value.
    pub fn bad_request(error: impl std::fmt::Display) -> Self {
        Self::BadRequest(error.to_string())
    }

    /// Report an operation the authenticated actor may not perform.
    pub fn forbidden(error: impl std::fmt::Display) -> Self {
        Self::Forbidden(error.to_string())
    }
}

impl IntoResponse for AdminError {
    fn into_response(self) -> axum::response::Response {
        let status = match &self {
            AdminError::NotFound => StatusCode::NOT_FOUND,
            AdminError::Forbidden(_) => StatusCode::FORBIDDEN,
            AdminError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AdminError::FormError(_) | AdminError::Internal(_) | AdminError::Message(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };

        if status.is_server_error() {
            // Keep the detailed error in the server log. The response body must
            // not expose database schema, constraint names, or backend errors.
            tracing::error!(error = %self, "admin request failed");
        }

        let public_message = match status {
            StatusCode::NOT_FOUND => "Not found",
            StatusCode::FORBIDDEN => "Forbidden",
            StatusCode::BAD_REQUEST => "Bad request",
            _ => "Internal server error",
        };
        (status, public_message).into_response()
    }
}
