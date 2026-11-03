use axum::{http::request::Parts, Router};
use serde_json::Value;

use crate::state::AppState;

/// Static metadata for an admin module (URLs, labels, and list columns).
pub struct AdminMeta {
    pub model_name: &'static str,
    pub verbose_name: &'static str,
    pub verbose_name_plural: &'static str,
    pub group_title: &'static str,
    pub list_columns: &'static [&'static str],
    pub id_column_name: &'static str,
    pub link_column_indexes: &'static [usize],
}

impl AdminMeta {
    pub const fn new(
        model_name: &'static str,
        verbose_name: &'static str,
        verbose_name_plural: &'static str,
        group_title: &'static str,
        list_columns: &'static [&'static str],
    ) -> Self {
        Self {
            model_name,
            verbose_name,
            verbose_name_plural,
            group_title,
            list_columns,
            id_column_name: "id",
            link_column_indexes: &[0],
        }
    }

    pub fn link_value<'a>(&self, row: &'a Value) -> &'a str {
        row.get(self.id_column_name).unwrap().as_str().unwrap()
    }
}

/// A mounted admin module. Implementations provide their metadata and complete
/// router, including any module-specific routes.
pub trait AdminModule: Send + Sync + 'static {
    fn metadata(&self) -> &'static AdminMeta;
    fn routes(&self) -> Router<AppState>;
}

#[derive(Clone, Copy, Debug)]
pub enum AdminPermission {
    Any,
    Add,
    Change,
    Delete,
    View,
}

/// Host-provided authorization used by the reusable admin CRUD handlers.
#[async_trait::async_trait]
pub trait AdminAuthorizer: Send + Sync + 'static {
    async fn is_allowed(
        &self,
        parts: &mut Parts,
        state: &AppState,
        model_name: &str,
        permission: AdminPermission,
    ) -> bool;
}
