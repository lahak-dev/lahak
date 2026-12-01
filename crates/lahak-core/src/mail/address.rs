use std::{fmt, str::FromStr};

use lettre::message::Mailbox;

use super::EmailError;

/// A validated email address with an optional display name.
///
/// Construct addresses through [`EmailAddress::parse`] or
/// [`EmailAddress::new`] rather than concatenating display names and
/// addresses. Display names and addresses are encoded by the mail transport
/// when the message is formatted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmailAddress {
    name: Option<String>,
    email: lettre::Address,
}

impl EmailAddress {
    /// Parse an address in either `user@example.com` or
    /// `Display Name <user@example.com>` form.
    pub fn parse(value: impl AsRef<str>) -> Result<Self, EmailError> {
        let value = value.as_ref();
        let mailbox: Mailbox = value
            .parse()
            .map_err(|error| EmailError::InvalidAddress(format!("{value}: {error}")))?;
        Self::from_mailbox(mailbox)
    }

    /// Build an address from a display name and addr-spec.
    pub fn new(name: Option<String>, email: impl AsRef<str>) -> Result<Self, EmailError> {
        let email_text = email.as_ref();
        if name
            .as_deref()
            .is_some_and(|name| name.chars().any(char::is_control))
        {
            return Err(EmailError::InvalidAddress(
                "display name contains a control character".to_owned(),
            ));
        }

        let email = email_text
            .parse::<lettre::Address>()
            .map_err(|error| EmailError::InvalidAddress(format!("{email_text}: {error}")))?;

        Ok(Self {
            name: name.filter(|name| !name.is_empty()),
            email,
        })
    }

    /// The display name, if one was supplied.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The addr-spec portion, without the display name.
    pub fn address(&self) -> String {
        self.email.to_string()
    }

    pub(crate) fn to_mailbox(&self) -> Mailbox {
        Mailbox::new(self.name.clone(), self.email.clone())
    }

    fn from_mailbox(mailbox: Mailbox) -> Result<Self, EmailError> {
        if mailbox
            .name
            .as_deref()
            .is_some_and(|name| name.chars().any(char::is_control))
        {
            return Err(EmailError::InvalidAddress(
                "display name contains a control character".to_owned(),
            ));
        }

        Ok(Self {
            name: mailbox.name.filter(|name| !name.is_empty()),
            email: mailbox.email,
        })
    }
}

impl fmt::Display for EmailAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.to_mailbox())
    }
}

impl FromStr for EmailAddress {
    type Err = EmailError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[cfg(test)]
mod tests {
    use super::EmailAddress;

    #[test]
    fn parses_display_names_and_addr_specs() {
        let address = EmailAddress::parse("Lahak <no-reply@example.com>").unwrap();

        assert_eq!(address.name(), Some("Lahak"));
        assert_eq!(address.address(), "no-reply@example.com");
        assert_eq!(address.to_string(), "Lahak <no-reply@example.com>");
    }

    #[test]
    fn rejects_newlines_in_addresses() {
        assert!(EmailAddress::parse("user@example.com\r\nBcc: evil@example.com").is_err());
        assert!(EmailAddress::new(Some("Bad\r\nName".to_owned()), "user@example.com").is_err());
    }

    #[test]
    fn rejects_invalid_addresses() {
        assert!(EmailAddress::parse("not an address").is_err());
    }
}
