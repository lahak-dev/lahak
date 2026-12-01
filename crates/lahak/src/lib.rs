//! The opinionated entry point for Lahak applications.
//!
//! Most applications depend on this crate and start with:
//!
//! ```rust,ignore
//! fn main() -> Result<(), lahak::Error> {
//!     lahak::run(my_app::register_apps)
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

pub use run::{run, run_async, Error};
pub use server::{build_application, build_application_with_mailers};

mod run;
