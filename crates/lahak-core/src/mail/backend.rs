use async_trait::async_trait;

use super::{EmailError, EmailMessage};

/// The result of handing a message to a backend.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SendReceipt {
    /// Name of the backend that accepted the message.
    pub backend: &'static str,
    /// Backend-assigned message identifier, when available.
    pub message_id: Option<String>,
}

impl SendReceipt {
    /// Create a receipt for a successful send.
    pub fn new(backend: &'static str) -> Self {
        Self {
            backend,
            message_id: None,
        }
    }

    /// Attach a backend-assigned message identifier.
    pub fn with_message_id(mut self, message_id: impl Into<String>) -> Self {
        self.message_id = Some(message_id.into());
        self
    }
}

/// A transport that can deliver composed email messages.
///
/// Implement this trait to add a provider such as Mailgun, SES, Postmark, or
/// a test helper. Implementations should return an error rather than silently
/// dropping messages.
#[async_trait]
pub trait EmailBackend: Send + Sync + 'static {
    /// A stable name for logs, receipts, and diagnostics.
    fn name(&self) -> &'static str;

    /// Deliver one message.
    async fn send(&self, message: &EmailMessage) -> Result<SendReceipt, EmailError>;

    /// Deliver a batch of messages.
    ///
    /// The default implementation sends one message at a time. Backends that
    /// support a provider batch API can override this method.
    async fn send_many(&self, messages: &[EmailMessage]) -> Result<Vec<SendReceipt>, EmailError> {
        let mut receipts = Vec::with_capacity(messages.len());
        for message in messages {
            receipts.push(self.send(message).await?);
        }
        Ok(receipts)
    }
}
