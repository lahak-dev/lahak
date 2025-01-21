use std::sync::Arc;

use axum::routing::get;
use axum::Router;

use crate::core::state::AppState;

use super::routes::admin_list;

pub trait AdminModule: Send + Sync + 'static {
    /// The title to display in the admin site. Will be translated with fluent
    fn get_verbose_name_plural(&self) -> &'static str;

    /// The title to display in the admin site. Will be translated with fluent
    fn get_verbose_name(&self) -> &'static str;

    /// The model name (will be used in URLs, created permission, etc)
    fn get_model_name(&self) -> &'static str;

    /// The group title to display in the admin site.
    /// Models with the same group title will be grouped together.
    /// The group title will be translated with fluent.
    fn get_group_title(&self) -> &'static str;

    /// Get the routes for this admin module.
    /// Extend/modify in implementing structs if needed
    fn get_routes(self: Arc<Self>) -> Router<AppState> {
        Router::new().route("/", get(admin_list))
    }
}
