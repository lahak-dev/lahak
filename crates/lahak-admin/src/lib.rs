pub mod admin;

pub use admin::{AdminApp, AdminSite};

#[derive(rust_embed::RustEmbed, Clone)]
#[folder = "assets/"]
pub struct StaticAssets;
