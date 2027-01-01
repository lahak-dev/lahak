#![warn(missing_docs)]

//! The opinionated entry point for Lahak applications.
//!
//! Most applications depend on this crate and start with:
//!
//! ```rust,ignore
//! fn main() -> Result<(), lahak::Error> {
//!     lahak::run!(my_app::register_apps)
//! }
//! ```
//!
//! The sub-crates remain available for applications that need to assemble
//! their own server or depend on individual pieces.
//!
//! The framework's supporting libraries (`askama`, `axum`, `axum_csrf`,
//! `clap`, `fluent_templates`, `rust_embed`, `serde`, `serde_json`, `sqlx`,
//! `time`, `tokio`, `tower_http`, `tower_livereload`, `tower_sessions`,
//! `tower_sessions_core`, `tower_sessions_sqlx_store`, `tracing`, and
//! `validator`) are re-exported at the crate root so applications can use them
//! without listing matching versions in `Cargo.toml`.
//!
//! Derive and attribute macros that resolve their crate by absolute path can
//! still require a direct dependency or their crate-path attribute. For
//! example, use `#[template(askama = lahak::askama)]`,
//! `#[serde(crate = "lahak::serde")]`, and
//! `#[validate(crate = "lahak::validator")]` when relying on the re-exports.
//! Macros that hard-code absolute crate paths (`sqlx::FromRow` and
//! `time::macros`) still need a direct dependency when those macros are used.

#[cfg(feature = "admin")]
pub use lahak_admin as admin;
pub use lahak_auth as auth;
pub use lahak_core as core;

pub use lahak_core::{feed, http, i18n, i18n_args, l10n, mail, url_args, urls};
pub use lahak_derive::{CsrfProtected, FromRow, LahakForm, TemplateResponse};

pub use askama;
pub use async_trait::async_trait;
pub use axum;
pub use axum_csrf;
pub use clap;
pub use fluent_templates;
pub use rust_embed;
pub use serde;
pub use serde_json;
pub use sqlx;
pub use time;
pub use tokio;
pub use tower_http;
pub use tower_livereload;
pub use tower_sessions;
pub use tower_sessions_core;
pub use tower_sessions_sqlx_store;
pub use tracing;
pub use validator;

pub mod checks;
pub mod prelude;
pub mod server;

pub use lahak_core::cli::CliMetadata;
pub use run::{run, run_async, run_async_with, run_with, Error};
pub use server::{build_application, build_application_with_mailers};

/// Run a Lahak application using this package's Cargo metadata as the CLI
/// identity.
///
/// The package name and version are shown by `--version`, and the package
/// description is used as the `--help` header.
///
/// ```rust,ignore
/// fn main() -> Result<(), lahak::Error> {
///     lahak::run!(my_app::register_apps)
/// }
/// ```
///
/// Use [`run()`] or [`run_with`](crate::run_with) when the entry point is not a
/// Cargo package or needs explicit metadata.
#[macro_export]
macro_rules! run {
    ($register_apps:expr $(,)?) => {
        $crate::run_with(
            $crate::CliMetadata::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
                .with_about(env!("CARGO_PKG_DESCRIPTION")),
            $register_apps,
        )
    };
}

mod run;
