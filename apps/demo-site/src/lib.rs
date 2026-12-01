#![warn(missing_docs)]

//! Demo website used to exercise and document Lahak.
//!
//! The demo registers the built-in authentication app, a homepage with a
//! health-check endpoint, and the admin site.

pub use lahak::{auth, core};

/// The demo homepage and health-check app.
pub mod homepage_and_health;

use lahak::core::app::AppRegistration;
use lahak::core::configuration::Settings;

/// Register the demo application's apps and validate their registrations.
pub fn register_apps(_settings: &Settings) -> Vec<AppRegistration> {
    let registrations = vec![homepage_and_health::register(), auth::register()];
    lahak::core::app::validate_registrations(&registrations).expect("invalid app registrations");
    registrations
}
