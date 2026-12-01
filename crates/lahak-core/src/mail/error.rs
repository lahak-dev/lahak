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

/// Escape control characters and truncate untrusted input before including it
/// in an error message.
///
/// Errors are commonly logged or rendered without extra escaping. Returning a
/// raw CR/LF from a rejected address or header could otherwise forge log lines
/// or inject markup into an error page.
pub(crate) fn sanitize_error_input(value: &str) -> String {
    const MAX_CHARS: usize = 128;

    let mut output = String::new();
    let mut chars = value.chars();

    for _ in 0..MAX_CHARS {
        match chars.next() {
            Some(ch) => output.extend(ch.escape_debug()),
            None => return output,
        }
    }

    if chars.next().is_some() {
        output.push('…');
    }

    output
}
