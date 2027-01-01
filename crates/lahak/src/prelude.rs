//! Common imports for Lahak applications.
//!
//! ```rust,ignore
//! use lahak::prelude::*;
//! ```
//!
//! The prelude intentionally excludes `askama` and `axum` items that would
//! shadow derive macros or framework-specific names; import those from
//! [`lahak::askama`](crate::askama) and [`lahak::axum`](crate::axum) when
//! needed.

pub use lahak_auth::AuthSession;
pub use lahak_core::app::{AppRegistration, CliCommandRegistry};
pub use lahak_core::cli::CliMetadata;
pub use lahak_core::configuration::Settings;
pub use lahak_core::extractors::{TemplateMeta, TemplateMetaExtensions, TemplateMetaProvider};
pub use lahak_core::feed::{Author, Enclosure, Feed, FeedFormat, FeedItem};
pub use lahak_core::http::cache::{CacheControl, ETag, LastModified, Validators};
pub use lahak_core::i18n::CurrentLanguage;
pub use lahak_core::i18n_args;
pub use lahak_core::l10n::{Formatter as L10nFormatter, Style};
pub use lahak_core::mail::{EmailAddress, EmailMessage, Mailer, Mailers};
pub use lahak_core::state::AppState;
pub use lahak_core::url_args;
pub use lahak_core::urls::{self, AppRouter, NamedRoute, RouteManifest, UrlArgs};

pub use lahak_derive::{CsrfProtected, FromRow, LahakForm, TemplateResponse};

pub use axum::Router;
