use std::{collections::HashMap, sync::Arc};

use super::{
    EmailAddress, EmailBackend, EmailError, EmailMessage, Inbox, MemoryBackend, SendReceipt,
};

/// One configured email sender.
#[derive(Clone)]
pub struct Mailer {
    alias: String,
    backend: Arc<dyn EmailBackend>,
    default_from: EmailAddress,
}

impl Mailer {
    /// Create a mailer with a stable alias, backend, and default sender.
    pub fn new(
        alias: impl Into<String>,
        backend: Arc<dyn EmailBackend>,
        default_from: EmailAddress,
    ) -> Self {
        Self {
            alias: alias.into(),
            backend,
            default_from,
        }
    }

    /// The mailer alias, such as `default`.
    pub fn alias(&self) -> &str {
        &self.alias
    }

    /// The underlying backend.
    pub fn backend(&self) -> &dyn EmailBackend {
        self.backend.as_ref()
    }

    /// The sender used when a message does not set one explicitly.
    pub fn default_from(&self) -> &EmailAddress {
        &self.default_from
    }

    /// Deliver one message.
    pub async fn send(&self, mut message: EmailMessage) -> Result<SendReceipt, EmailError> {
        message.set_default_from(self.default_from.clone());
        ensure_recipients(&message)?;
        self.backend.send(&message).await
    }

    /// Deliver several messages through this mailer.
    pub async fn send_many(
        &self,
        messages: Vec<EmailMessage>,
    ) -> Result<Vec<SendReceipt>, EmailError> {
        let messages = messages
            .into_iter()
            .map(|mut message| {
                message.set_default_from(self.default_from.clone());
                message
            })
            .collect::<Vec<_>>();

        for message in &messages {
            ensure_recipients(message)?;
        }

        self.backend.send_many(&messages).await
    }

    /// Convenience for a single plain-text message.
    pub async fn send_text(
        &self,
        to: impl Into<String>,
        subject: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<SendReceipt, EmailError> {
        let message = EmailMessage::builder()
            .to(to)
            .subject(subject)
            .text(text)
            .build()?;
        self.send(message).await
    }

    /// Create a mailer that captures messages in an in-memory inbox.
    pub fn memory(from: impl AsRef<str>) -> Result<(Self, Inbox), EmailError> {
        let backend = Arc::new(MemoryBackend::new());
        let inbox = backend.inbox();
        let mailer = Self::new("default", backend, EmailAddress::parse(from)?);
        Ok((mailer, inbox))
    }
}

/// A registry of configured mailers.
///
/// The default mailer is always present. Additional aliases can be added when
/// an application needs more than one delivery configuration.
#[derive(Clone)]
pub struct Mailers {
    default: Mailer,
    aliases: HashMap<String, Mailer>,
}

impl Mailers {
    /// Create a registry with one default mailer.
    pub fn new(default: Mailer) -> Self {
        Self {
            default,
            aliases: HashMap::new(),
        }
    }

    /// The default mailer.
    pub fn default(&self) -> &Mailer {
        &self.default
    }

    /// Return a mailer by alias.
    pub fn get(&self, alias: &str) -> Result<&Mailer, EmailError> {
        if alias == "default" {
            return Ok(&self.default);
        }

        self.aliases
            .get(alias)
            .ok_or_else(|| EmailError::MailerNotFound(alias.to_owned()))
    }

    /// Add a named mailer.
    pub fn add_alias(
        &mut self,
        alias: impl Into<String>,
        mailer: Mailer,
    ) -> Result<(), EmailError> {
        let alias = alias.into();
        if alias.is_empty() || alias == "default" {
            return Err(EmailError::Configuration(format!(
                "invalid mailer alias `{alias}`"
            )));
        }
        if self.aliases.contains_key(&alias) {
            return Err(EmailError::Configuration(format!(
                "duplicate mailer alias `{alias}`"
            )));
        }
        self.aliases.insert(alias, mailer);
        Ok(())
    }

    /// Create a registry whose default mailer captures into an inbox.
    pub fn memory(from: impl AsRef<str>) -> Result<(Self, Inbox), EmailError> {
        let (mailer, inbox) = Mailer::memory(from)?;
        Ok((Self::new(mailer), inbox))
    }
}

fn ensure_recipients(message: &EmailMessage) -> Result<(), EmailError> {
    if message.recipients().next().is_none() {
        return Err(EmailError::NoRecipients);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Mailer, Mailers};
    use crate::mail::{EmailError, EmailMessage};

    #[tokio::test]
    async fn memory_mailer_applies_default_sender_and_captures() {
        let (mailer, inbox) = Mailer::memory("Lahak <no-reply@example.com>").unwrap();
        let message = EmailMessage::builder()
            .to("user@example.com")
            .subject("Welcome")
            .text("Hello")
            .build()
            .unwrap();

        mailer.send(message).await.unwrap();

        let captured = inbox.messages();
        assert_eq!(captured.len(), 1);
        assert_eq!(
            captured[0].from().map(|from| from.to_string()),
            Some("Lahak <no-reply@example.com>".to_owned())
        );
        assert_eq!(captured[0].subject(), "Welcome");
    }

    #[tokio::test]
    async fn mailer_rejects_messages_without_recipients() {
        let (mailer, _inbox) = Mailer::memory("no-reply@example.com").unwrap();
        let message = EmailMessage::builder()
            .subject("No one")
            .text("Hello")
            .build()
            .unwrap();

        assert!(matches!(
            mailer.send(message).await,
            Err(EmailError::NoRecipients)
        ));
    }

    #[test]
    fn mailers_resolve_default_and_named_aliases() {
        let (mailer, _inbox) = Mailer::memory("no-reply@example.com").unwrap();
        let mut mailers = Mailers::new(mailer.clone());

        assert_eq!(mailers.default().alias(), "default");
        assert!(matches!(
            mailers.get("default"),
            Ok(default) if std::ptr::eq(default, mailers.default())
        ));
        assert!(matches!(
            mailers.get("missing"),
            Err(EmailError::MailerNotFound(alias)) if alias == "missing"
        ));

        mailers.add_alias("notifications", mailer.clone()).unwrap();
        assert_eq!(mailers.get("notifications").unwrap().alias(), "default");
        assert!(mailers.add_alias("notifications", mailer).is_err());
    }

    #[tokio::test]
    async fn batch_send_returns_one_receipt_per_message() {
        let (mailer, inbox) = Mailer::memory("no-reply@example.com").unwrap();
        let messages = vec![
            EmailMessage::new("a@example.com", "One", "First").unwrap(),
            EmailMessage::new("b@example.com", "Two", "Second").unwrap(),
        ];

        let receipts = mailer.send_many(messages).await.unwrap();

        assert_eq!(receipts.len(), 2);
        assert_eq!(inbox.len(), 2);
        assert_eq!(receipts[0].backend, "memory");
    }

    #[tokio::test]
    async fn backend_batch_default_is_available_to_custom_backends() {
        let (mailer, _inbox) = Mailer::memory("no-reply@example.com").unwrap();
        let messages = vec![EmailMessage::new("a@example.com", "One", "First").unwrap()];
        let receipts = mailer.backend().send_many(&messages).await.unwrap();
        assert_eq!(receipts.len(), 1);
    }
}
