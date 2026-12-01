use async_trait::async_trait;

use crate::mail::{EmailBackend, EmailError, EmailMessage, SendReceipt};

/// A backend that rejects every message.
///
/// Use this when email is intentionally disabled. Sending fails loudly rather
/// than silently dropping messages.
#[derive(Clone, Copy, Debug, Default)]
pub struct DisabledBackend;

#[async_trait]
impl EmailBackend for DisabledBackend {
    fn name(&self) -> &'static str {
        "disabled"
    }

    async fn send(&self, _message: &EmailMessage) -> Result<SendReceipt, EmailError> {
        Err(EmailError::Disabled)
    }
}
