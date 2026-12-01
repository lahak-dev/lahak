use async_trait::async_trait;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::configuration::settings::{EmailSettings, EmailTls};
use crate::mail::{EmailBackend, EmailError, EmailMessage, SendReceipt};

/// Delivers messages through an SMTP relay.
#[derive(Clone, Debug)]
pub struct SmtpBackend {
    transport: AsyncSmtpTransport<Tokio1Executor>,
}

impl SmtpBackend {
    /// Build an SMTP backend from email settings.
    pub fn from_settings(settings: &EmailSettings) -> Result<Self, EmailError> {
        let mut builder = match settings.tls {
            EmailTls::Implicit => AsyncSmtpTransport::<Tokio1Executor>::relay(&settings.host)
                .map_err(|error| EmailError::backend("smtp", error))?,
            EmailTls::StartTls => {
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&settings.host)
                    .map_err(|error| EmailError::backend("smtp", error))?
            }
            EmailTls::None => {
                AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&settings.host)
            }
        };

        builder = builder.port(settings.effective_port());

        if !settings.username.is_empty() {
            builder = builder.credentials(Credentials::new(
                settings.username.clone(),
                settings.password.clone(),
            ));
        }

        if let Some(timeout) = settings.timeout() {
            builder = builder.timeout(Some(timeout));
        }

        Ok(Self {
            transport: builder.build(),
        })
    }
}

#[async_trait]
impl EmailBackend for SmtpBackend {
    fn name(&self) -> &'static str {
        "smtp"
    }

    async fn send(&self, message: &EmailMessage) -> Result<SendReceipt, EmailError> {
        let message = message.to_lettre_message()?;
        self.transport
            .send(message)
            .await
            .map_err(|error| EmailError::backend(self.name(), error))?;

        Ok(SendReceipt::new(self.name()))
    }
}
