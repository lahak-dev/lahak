use async_trait::async_trait;
use lettre::AsyncTransport;

use crate::mail::{EmailBackend, EmailError, EmailMessage, SendReceipt};

/// Adapts any lettre [`AsyncTransport`] into a Lahak [`EmailBackend`].
///
/// Use this to plug a custom lettre transport into Lahak without writing the
/// associated-type adapter yourself. Backends implemented directly against
/// [`EmailBackend`] can use provider APIs that are not SMTP-based.
#[derive(Clone, Debug)]
pub struct LettreBackend<T> {
    name: &'static str,
    transport: T,
}

impl<T> LettreBackend<T> {
    /// Create an adapter with a stable name for logs and receipts.
    pub fn new(name: &'static str, transport: T) -> Self {
        Self { name, transport }
    }

    /// Access the wrapped lettre transport.
    pub fn transport(&self) -> &T {
        &self.transport
    }
}

#[async_trait]
impl<T> EmailBackend for LettreBackend<T>
where
    T: AsyncTransport + Send + Sync + 'static,
    T::Ok: Send + 'static,
    T::Error: std::error::Error + Send + Sync + 'static,
{
    fn name(&self) -> &'static str {
        self.name
    }

    async fn send(&self, message: &EmailMessage) -> Result<SendReceipt, EmailError> {
        let message = message.to_lettre_message()?;
        self.transport
            .send(message)
            .await
            .map_err(|error| EmailError::backend(self.name, error))?;

        Ok(SendReceipt::new(self.name))
    }
}

#[cfg(test)]
mod tests {
    use lettre::transport::stub::AsyncStubTransport;

    use super::LettreBackend;
    use crate::mail::{EmailBackend, EmailMessage};

    #[tokio::test]
    async fn adapts_lettre_transports() {
        let backend = LettreBackend::new("stub", AsyncStubTransport::new_ok());
        let message = EmailMessage::builder()
            .from("sender@example.com")
            .to("recipient@example.com")
            .subject("Adapted")
            .text("Hello")
            .build()
            .unwrap();

        let receipt = backend.send(&message).await.unwrap();

        assert_eq!(receipt.backend, "stub");
        assert_eq!(backend.transport().messages().await.len(), 1);
    }
}
