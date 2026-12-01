use std::collections::BTreeMap;

use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Message, MultiPart, SinglePart};

use super::{EmailAddress, EmailError};

/// A validated alternative body part, such as an HTML version of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmailAlternative {
    content_type: String,
    content: String,
}

impl EmailAlternative {
    /// Create a new alternative body part.
    pub fn new(
        content_type: impl Into<String>,
        content: impl Into<String>,
    ) -> Result<Self, EmailError> {
        let content_type = content_type.into();
        content_type.parse::<ContentType>().map_err(|error| {
            EmailError::InvalidHeader(format!("content type {content_type}: {error}"))
        })?;

        Ok(Self {
            content_type,
            content: content.into(),
        })
    }

    /// The MIME type of this body part.
    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    /// The body content.
    pub fn content(&self) -> &str {
        &self.content
    }

    fn is_text(&self, mime_type: &str) -> bool {
        self.content_type
            .split(';')
            .next()
            .is_some_and(|value| value.trim().eq_ignore_ascii_case(mime_type))
    }

    fn is_text_type(&self) -> bool {
        self.content_type
            .split(';')
            .next()
            .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("text/"))
    }
}

/// A message to be delivered by a [`crate::mail::EmailBackend`].
///
/// Messages are created through [`EmailMessage::builder`] or
/// [`EmailMessage::new`]. Fields are private so additional message features,
/// such as attachments or provider-specific options, can be added without
/// breaking callers and backend implementations.
#[derive(Clone, Debug)]
pub struct EmailMessage {
    from: Option<EmailAddress>,
    to: Vec<EmailAddress>,
    cc: Vec<EmailAddress>,
    bcc: Vec<EmailAddress>,
    reply_to: Vec<EmailAddress>,
    subject: String,
    text: String,
    alternatives: Vec<EmailAlternative>,
    headers: BTreeMap<String, String>,
}

impl EmailMessage {
    /// Start building a new message.
    pub fn builder() -> EmailMessageBuilder {
        EmailMessageBuilder::default()
    }

    /// Create a simple plain-text message.
    pub fn new(
        to: impl Into<String>,
        subject: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<Self, EmailError> {
        Self::builder().to(to).subject(subject).text(text).build()
    }

    /// The message sender, if set explicitly.
    pub fn from(&self) -> Option<&EmailAddress> {
        self.from.as_ref()
    }

    /// Primary recipients.
    pub fn to(&self) -> &[EmailAddress] {
        &self.to
    }

    /// Carbon-copy recipients.
    pub fn cc(&self) -> &[EmailAddress] {
        &self.cc
    }

    /// Blind carbon-copy recipients.
    pub fn bcc(&self) -> &[EmailAddress] {
        &self.bcc
    }

    /// Reply-To recipients.
    pub fn reply_to(&self) -> &[EmailAddress] {
        &self.reply_to
    }

    /// The subject line.
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// The plain-text body.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The first `text/html` alternative, if present.
    pub fn html(&self) -> Option<&str> {
        self.alternatives
            .iter()
            .find(|alternative| alternative.is_text("text/html"))
            .map(EmailAlternative::content)
    }

    /// All alternative body parts.
    pub fn alternatives(&self) -> &[EmailAlternative] {
        &self.alternatives
    }

    /// Extra message headers.
    pub fn headers(&self) -> &BTreeMap<String, String> {
        &self.headers
    }

    /// Return one extra header by name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header_name, _)| header_name.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Iterate over every recipient in To, Cc, and Bcc.
    pub fn recipients(&self) -> impl Iterator<Item = &EmailAddress> {
        self.to.iter().chain(self.cc.iter()).chain(self.bcc.iter())
    }

    /// Return whether the plain-text body and all text alternatives contain
    /// `text`.
    pub fn body_contains(&self, text: &str) -> bool {
        if !self.text.contains(text) {
            return false;
        }

        self.alternatives
            .iter()
            .filter(|alternative| alternative.is_text_type())
            .all(|alternative| alternative.content.contains(text))
    }

    pub(crate) fn set_default_from(&mut self, from: EmailAddress) {
        if self.from.is_none() {
            self.from = Some(from);
        }
    }

    pub(crate) fn to_lettre_message(&self) -> Result<Message, EmailError> {
        let from = self
            .from
            .as_ref()
            .ok_or_else(|| EmailError::Configuration("email message has no sender".to_owned()))?;

        let mut builder = Message::builder().from(from.to_mailbox());
        for address in &self.to {
            builder = builder.to(address.to_mailbox());
        }
        for address in &self.cc {
            builder = builder.cc(address.to_mailbox());
        }
        for address in &self.bcc {
            builder = builder.bcc(address.to_mailbox());
        }
        for address in &self.reply_to {
            builder = builder.reply_to(address.to_mailbox());
        }

        builder = builder.subject(self.subject.clone());

        for (name, value) in &self.headers {
            let name = HeaderName::new_from_ascii(name.clone())
                .map_err(|error| EmailError::InvalidHeader(format!("{name}: {error}")))?;
            builder = builder.raw_header(HeaderValue::new(name, value.clone()));
        }

        if self.alternatives.is_empty() {
            builder
                .header(ContentType::TEXT_PLAIN)
                .body(self.text.clone())
                .map_err(EmailError::build)
        } else {
            let mut multipart =
                MultiPart::alternative().singlepart(SinglePart::plain(self.text.clone()));

            for alternative in &self.alternatives {
                let content_type =
                    alternative
                        .content_type
                        .parse::<ContentType>()
                        .map_err(|error| {
                            EmailError::InvalidHeader(format!(
                                "content type {}: {error}",
                                alternative.content_type
                            ))
                        })?;
                multipart = multipart.singlepart(
                    SinglePart::builder()
                        .header(content_type)
                        .body(alternative.content.clone()),
                );
            }

            builder.multipart(multipart).map_err(EmailError::build)
        }
    }
}

/// Builder for [`EmailMessage`].
#[derive(Clone, Debug, Default)]
pub struct EmailMessageBuilder {
    from: Option<String>,
    to: Vec<String>,
    cc: Vec<String>,
    bcc: Vec<String>,
    reply_to: Vec<String>,
    subject: String,
    text: String,
    alternatives: Vec<(String, String)>,
    headers: BTreeMap<String, String>,
}

impl EmailMessageBuilder {
    /// Set the sender. If omitted, the selected mailer's default sender is
    /// used.
    pub fn from(mut self, from: impl Into<String>) -> Self {
        self.from = Some(from.into());
        self
    }

    /// Add a primary recipient.
    pub fn to(mut self, to: impl Into<String>) -> Self {
        self.to.push(to.into());
        self
    }

    /// Add a carbon-copy recipient.
    pub fn cc(mut self, cc: impl Into<String>) -> Self {
        self.cc.push(cc.into());
        self
    }

    /// Add a blind carbon-copy recipient.
    pub fn bcc(mut self, bcc: impl Into<String>) -> Self {
        self.bcc.push(bcc.into());
        self
    }

    /// Add a Reply-To recipient.
    pub fn reply_to(mut self, reply_to: impl Into<String>) -> Self {
        self.reply_to.push(reply_to.into());
        self
    }

    /// Set the subject.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = subject.into();
        self
    }

    /// Set the plain-text body.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self
    }

    /// Add an HTML alternative body.
    pub fn html(self, html: impl Into<String>) -> Self {
        self.alternative("text/html", html)
    }

    /// Add an alternative body with the given MIME type.
    pub fn alternative(
        mut self,
        content_type: impl Into<String>,
        content: impl Into<String>,
    ) -> Self {
        self.alternatives
            .push((content_type.into(), content.into()));
        self
    }

    /// Add an extra header. Address headers and headers managed by the mail
    /// transport are rejected.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }

    /// Validate addresses, headers, and body parts and build the message.
    pub fn build(self) -> Result<EmailMessage, EmailError> {
        validate_header_value("subject", &self.subject)?;

        let from = self.from.map(EmailAddress::parse).transpose()?;
        let to = parse_addresses(self.to)?;
        let cc = parse_addresses(self.cc)?;
        let bcc = parse_addresses(self.bcc)?;
        let reply_to = parse_addresses(self.reply_to)?;

        let mut headers = BTreeMap::new();
        for (name, value) in self.headers {
            validate_header(&name, &value)?;
            headers.insert(name, value);
        }

        let alternatives = self
            .alternatives
            .into_iter()
            .map(|(content_type, content)| EmailAlternative::new(content_type, content))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(EmailMessage {
            from,
            to,
            cc,
            bcc,
            reply_to,
            subject: self.subject,
            text: self.text,
            alternatives,
            headers,
        })
    }
}

fn parse_addresses(values: Vec<String>) -> Result<Vec<EmailAddress>, EmailError> {
    values
        .into_iter()
        .map(EmailAddress::parse)
        .collect::<Result<Vec<_>, _>>()
}

fn validate_header(name: &str, value: &str) -> Result<(), EmailError> {
    const RESERVED: &[&str] = &[
        "from",
        "to",
        "cc",
        "bcc",
        "reply-to",
        "subject",
        "date",
        "message-id",
        "content-type",
        "content-transfer-encoding",
        "mime-version",
    ];

    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(EmailError::InvalidHeader(name.to_owned()));
    }

    if RESERVED
        .iter()
        .any(|reserved| name.eq_ignore_ascii_case(reserved))
    {
        return Err(EmailError::InvalidHeader(format!(
            "{name} is managed by the email API"
        )));
    }

    validate_header_value(name, value)
}

fn validate_header_value(name: &str, value: &str) -> Result<(), EmailError> {
    if value.contains('\r') || value.contains('\n') {
        return Err(EmailError::InvalidHeader(format!(
            "{name} contains a newline"
        )));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::EmailMessage;

    #[test]
    fn builds_messages_with_alternatives_and_headers() {
        let message = EmailMessage::builder()
            .to("Alice <alice@example.com>")
            .cc("carol@example.com")
            .reply_to("support@example.com")
            .subject("Welcome")
            .text("Hello")
            .html("<p>Hello</p>")
            .header("List-Unsubscribe", "<mailto:unsubscribe@example.com>")
            .build()
            .unwrap();

        assert_eq!(message.to()[0].address(), "alice@example.com");
        assert_eq!(message.cc().len(), 1);
        assert_eq!(message.reply_to().len(), 1);
        assert_eq!(message.html(), Some("<p>Hello</p>"));
        assert!(message.body_contains("Hello"));
        assert_eq!(
            message.header("list-unsubscribe"),
            Some("<mailto:unsubscribe@example.com>")
        );
        assert_eq!(message.recipients().count(), 2);
    }

    #[test]
    fn rejects_newlines_in_subject_and_headers() {
        assert!(EmailMessage::builder()
            .to("alice@example.com")
            .subject("Hello\r\nBcc: evil@example.com")
            .text("Body")
            .build()
            .is_err());

        assert!(EmailMessage::builder()
            .to("alice@example.com")
            .subject("Hello")
            .header("X-Test", "value\r\nBcc: evil@example.com")
            .text("Body")
            .build()
            .is_err());
    }

    #[test]
    fn rejects_address_headers_in_extra_headers() {
        assert!(EmailMessage::builder()
            .to("alice@example.com")
            .subject("Hello")
            .header("Bcc", "evil@example.com")
            .text("Body")
            .build()
            .is_err());
    }
}
