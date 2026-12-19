#![warn(missing_docs)]

//! A reusable, typed admin site for Lahak applications.
//!
//! The admin framework provides list, form, history, and permission-aware
//! pages. Applications register typed CRUD modules or custom admin pages and
//! can disable the admin entirely by disabling the `admin` feature in `lahak`.

/// The admin site, module contracts, list state, routing, and history.
pub mod admin;
mod i18n;

pub use admin::adapter::{crud, CrudAdminModule};
pub use admin::list::{AdminListConfig, ListPage, ListQuery, ListView};
pub use admin::module::AdminFieldset;
pub use admin::AdminSite;
pub use i18n::LOCALES;
pub use lahak_core::admin::{AdminMeta, AdminMetaBuilder};

/// Embedded CSS and template assets owned by the admin crate.
#[derive(rust_embed::RustEmbed, Clone)]
#[folder = "$OUT_DIR/assets/"]
pub struct StaticAssets;

/// Build the route that serves the admin-owned assets under `/static/admin/`.
pub fn static_routes() -> axum::Router<lahak_core::state::AppState> {
    lahak_core::static_assets::named_static_routes(
        "admin",
        lahak_core::static_assets::AppStaticAssets::from_embed::<StaticAssets>(),
    )
}
