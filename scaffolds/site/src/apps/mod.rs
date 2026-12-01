//! Application registrations for this site.

pub mod homepage;

use crate::core::app::AppRegistration;
use crate::core::configuration::Settings;

/// Register the site's apps and validate their registrations.
pub fn register_apps(_settings: &Settings) -> Vec<AppRegistration> {
    let registrations = vec![homepage::register(), crate::auth::register()];
    crate::core::app::validate_registrations(&registrations).expect("invalid app registrations");
    registrations
}
