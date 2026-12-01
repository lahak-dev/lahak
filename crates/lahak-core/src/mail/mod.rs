//! Email message composition and pluggable delivery backends.
//!
//! [`EmailMessage`](crate::mail::EmailMessage) describes a message;
//! [`EmailBackend`](crate::mail::EmailBackend) delivers it. The built-in
//! backends cover SMTP, file output, console output, in-memory capture for
//! tests, and an explicit disabled backend. Applications can implement
//! [`EmailBackend`](crate::mail::EmailBackend) for providers such as Mailgun
//! or SES.

mod address;
mod backend;
mod backends;
mod error;
mod factory;
mod mailer;
mod message;

pub use address::EmailAddress;
pub use backend::{EmailBackend, SendReceipt};
pub use backends::{
    CapturedEmail, ConsoleBackend, DisabledBackend, FileBackend, Inbox, LettreBackend,
    MemoryBackend, SmtpBackend,
};
pub(crate) use error::sanitize_error_input;
pub use error::EmailError;
pub use factory::build_mailers;
pub use mailer::{Mailer, Mailers};
pub use message::{EmailAlternative, EmailMessage, EmailMessageBuilder};
