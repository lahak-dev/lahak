pub mod admin;
mod i18n;

pub use admin::adapter::{crud, CrudAdminModule};
pub use admin::list::{AdminListConfig, ListPage, ListQuery, ListView};
pub use admin::module::AdminFieldset;
pub use admin::AdminSite;
pub use i18n::LOCALES;
pub use lahak_core::admin::AdminMeta;

#[derive(rust_embed::RustEmbed, Clone)]
#[folder = "assets/"]
pub struct StaticAssets;
