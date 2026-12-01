use async_trait::async_trait;

use crate::mail::{EmailBackend, EmailError, EmailMessage, SendReceipt};

/// Writes formatted messages to standard output instead of delivering them.
///
/// This is the default development backend. It is not intended for production.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConsoleBackend;

#[async_trait]
impl EmailBackend for ConsoleBackend {
    fn name(&self) -> &'static str {
        "console"
    }

    async fn send(&self, message: &EmailMessage) -> Result<SendReceipt, EmailError> {
        let message = message.to_lettre_message()?;
        println!("{}", String::from_utf8_lossy(&message.formatted()));
        Ok(SendReceipt::new(self.name()))
    }
}
