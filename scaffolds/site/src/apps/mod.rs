pub mod homepage;

use lahak_core::app::AppRegistration;

pub fn register_apps() -> Vec<AppRegistration> {
    let registrations = vec![homepage::register(), crate::auth::register()];
    lahak_core::app::validate_registrations(&registrations)
        .expect("invalid app registrations");
    registrations
}
