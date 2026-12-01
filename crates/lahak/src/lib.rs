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

#[cfg(feature = "admin")]
pub use lahak_admin as admin;
pub use lahak_auth as auth;
pub use lahak_core as core;

pub use lahak_core::{i18n, i18n_args, mail, url_args, urls};
pub use lahak_derive::{CsrfProtected, FromRow, LahakForm, TemplateResponse};

pub use askama;
pub use axum;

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
