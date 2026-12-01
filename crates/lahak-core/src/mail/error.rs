use std::error::Error;

use thiserror::Error;

/// Errors raised while composing or delivering email.
#[derive(Debug, Error)]
pub enum EmailError {
    /// An address could not be parsed or contained unsafe characters.
    #[error("invalid email address `{0}`")]
    InvalidAddress(String),

    /// A header name or value was invalid.
    #[error("invalid email header `{0}`")]
    InvalidHeader(String),

    /// A message has no recipients.
    #[error("email message has no recipients")]
    NoRecipients,

    /// A message could not be built for the selected transport.
    #[error("could not build email message: {0}")]
    Build(String),

    /// The selected email configuration is incomplete or invalid.
    #[error("invalid email configuration: {0}")]
    Configuration(String),

    /// A named mailer is not configured.
    #[error("mailer `{0}` is not configured")]
    MailerNotFound(String),

    /// Email delivery is disabled by configuration.
    #[error("email is disabled")]
    Disabled,

    /// The selected backend failed to deliver the message.
    #[error("email backend `{backend}` failed: {source}")]
    Backend {
        /// Backend name, for logs and diagnostics.
        backend: &'static str,
        /// The underlying backend error.
        #[source]
        source: Box<dyn Error + Send + Sync>,
    },
}

impl EmailError {
    pub(crate) fn build(error: impl std::fmt::Display) -> Self {
        Self::Build(error.to_string())
    }

    pub(crate) fn backend(
        backend: &'static str,
        error: impl Error + Send + Sync + 'static,
    ) -> Self {
        Self::Backend {
            backend,
            source: Box::new(error),
        }
    }
}
