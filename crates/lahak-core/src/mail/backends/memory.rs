use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use uuid::Uuid;

use crate::mail::{EmailBackend, EmailError, EmailMessage, SendReceipt};

/// One message captured by [`MemoryBackend`].
#[derive(Clone, Debug)]
pub struct CapturedEmail {
    /// The message handed to the backend.
    pub message: EmailMessage,
    /// The receipt returned by the backend.
    pub receipt: SendReceipt,
}

/// An in-memory backend for tests and local development.
#[derive(Clone, Debug, Default)]
pub struct MemoryBackend {
    messages: Arc<Mutex<Vec<CapturedEmail>>>,
}

impl MemoryBackend {
    /// Create an empty memory backend.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return a handle to the messages captured by this backend.
    pub fn inbox(&self) -> Inbox {
        Inbox {
            messages: Arc::clone(&self.messages),
        }
    }
}

#[async_trait]
impl EmailBackend for MemoryBackend {
    fn name(&self) -> &'static str {
        "memory"
    }

    async fn send(&self, message: &EmailMessage) -> Result<SendReceipt, EmailError> {
        let receipt = SendReceipt::new(self.name()).with_message_id(Uuid::new_v4().to_string());
        self.messages
            .lock()
            .expect("memory email backend lock poisoned")
            .push(CapturedEmail {
                message: message.clone(),
                receipt: receipt.clone(),
            });

        Ok(receipt)
    }
}

/// A handle to the messages captured by a [`MemoryBackend`].
#[derive(Clone, Debug, Default)]
pub struct Inbox {
    messages: Arc<Mutex<Vec<CapturedEmail>>>,
}

impl Inbox {
    /// Return copies of all captured messages.
    pub fn messages(&self) -> Vec<EmailMessage> {
        self.captured()
            .into_iter()
            .map(|captured| captured.message)
            .collect()
    }

    /// Return copies of all captured messages and their receipts.
    pub fn captured(&self) -> Vec<CapturedEmail> {
        self.messages
            .lock()
            .expect("memory email inbox lock poisoned")
            .clone()
    }

    /// Number of captured messages.
    pub fn len(&self) -> usize {
        self.messages
            .lock()
            .expect("memory email inbox lock poisoned")
            .len()
    }

    /// Whether no messages have been captured.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Remove and return all captured messages.
    pub fn take(&self) -> Vec<CapturedEmail> {
        std::mem::take(
            &mut *self
                .messages
                .lock()
                .expect("memory email inbox lock poisoned"),
        )
    }

    /// Remove all captured messages.
    pub fn clear(&self) {
        self.messages
            .lock()
            .expect("memory email inbox lock poisoned")
            .clear();
    }
}

#[cfg(test)]
mod tests {
    use super::MemoryBackend;
    use crate::mail::EmailMessage;

    #[tokio::test]
    async fn captures_messages_in_the_inbox() {
        let backend = MemoryBackend::new();
        let inbox = backend.inbox();
        let message = EmailMessage::builder()
            .from("sender@example.com")
            .to("recipient@example.com")
            .subject("Captured")
            .text("Hello")
            .build()
            .unwrap();

        use crate::mail::EmailBackend;
        backend.send(&message).await.unwrap();

        assert_eq!(inbox.len(), 1);
        let captured = inbox.messages();
        assert_eq!(captured[0].subject(), "Captured");
        assert_eq!(captured[0].to()[0].address(), "recipient@example.com");
        assert!(!inbox.is_empty());

        inbox.clear();
        assert!(inbox.is_empty());
    }
}
