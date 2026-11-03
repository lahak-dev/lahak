pub mod admin;
mod i18n;

pub use admin::{AdminApp, AdminSite};
pub use i18n::LOCALES;

#[derive(rust_embed::RustEmbed, Clone)]
#[folder = "assets/"]
pub struct StaticAssets;
