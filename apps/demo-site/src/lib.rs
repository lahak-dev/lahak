pub use lahak::{auth, core};

pub mod homepage_and_health;

use lahak::core::app::AppRegistration;
use lahak::core::configuration::Settings;

pub fn register_apps(_settings: &Settings) -> Vec<AppRegistration> {
    let registrations = vec![homepage_and_health::register(), auth::register()];
    lahak::core::app::validate_registrations(&registrations).expect("invalid app registrations");
    registrations
}
