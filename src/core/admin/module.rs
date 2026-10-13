use axum::extract::Request;
use axum::routing::get;
use axum::Router;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::core::{
    extractors::TemplateMeta,
    forms::{CsrfProtected, LahakForm},
    state::AppState,
    widgets::Widget,
};

use super::errors::AdminError;
use super::routes::{
    admin_item_add_post, admin_item_delete, admin_item_delete_confirm, admin_item_edit,
    admin_item_edit_post, admin_item_new, admin_list,
};

/// Static metadata for an admin module (URLs, labels, list columns).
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

/// Data passed to [AdminModule::get_index_template] for rendering the list page.
pub struct AdminListContext {
    pub meta: TemplateMeta,
    pub admin_meta: &'static AdminMeta,
    pub rows: Vec<Value>,
    pub breadcrumbs: Vec<(String, String)>,
    pub can_add: bool,
}

/// Data passed to form template methods for rendering add/edit pages.
pub struct AdminFormContext<F: LahakForm> {
    pub meta: TemplateMeta,
    pub form: Option<F>,
    pub is_edit: bool,
    pub item_id: Option<String>,
    pub action_desc: String,
    pub breadcrumbs: Vec<(String, String)>,
    pub can_delete: bool,
}

/// A link displayed alongside the standard admin form buttons.
pub struct AdminFormAction {
    pub label: &'static str,
    pub url: String,
}

impl AdminFormAction {
    pub fn new(label: &'static str, url: impl Into<String>) -> Self {
        Self {
            label,
            url: url.into(),
        }
    }
}

/// Admin form that knows how to persist itself.
#[async_trait::async_trait]
pub trait AdminForm: LahakForm + CsrfProtected {
    async fn submit(&self, state: &AppState, id: Option<&str>) -> Result<String, AdminError>;

    async fn prepare(&mut self, _state: &AppState) -> Result<(), AdminError> {
        Ok(())
    }
}

#[derive(Default, serde::Deserialize, validator::Validate)]
pub struct NoAdminForm {
    #[serde(skip)]
    _private: (),
}

impl LahakForm for NoAdminForm {
    fn get_widgets(&self) -> Vec<Widget<'_>> {
        vec![]
    }

    fn add_error_to_field(
        &mut self,
        _field: &str,
        _error: &validator::ValidationError,
    ) -> Result<(), String> {
        Err("NoAdminForm has no fields".into())
    }

    fn get_errors(&self) -> Option<&crate::core::forms::FormErrors> {
        None
    }
}

impl CsrfProtected for NoAdminForm {
    fn authentication_token(&self) -> &str {
        ""
    }
}

#[async_trait::async_trait]
impl AdminForm for NoAdminForm {
    async fn submit(&self, _state: &AppState, _id: Option<&str>) -> Result<String, AdminError> {
        Err(AdminError::Message(
            "No form handler for this module".into(),
        ))
    }
}

#[async_trait::async_trait]
pub trait AdminModule: Send + Sync + 'static {
    const META: &'static AdminMeta;
    type AddForm: AdminForm + DeserializeOwned;
    type EditForm: AdminForm + DeserializeOwned;

    /// Whether this module supports changing existing items.
    fn supports_change() -> bool {
        true
    }

    /// Whether this module implements deletion for existing items.
    fn supports_delete() -> bool {
        true
    }

    /// Delete an item and return its display name.
    async fn delete(_state: &AppState, _id: &str) -> Result<String, AdminError> {
        Err(AdminError::Message(
            "No delete handler for this module".into(),
        ))
    }

    /// Return the display name used on the delete confirmation page.
    async fn get_delete_item(_state: &AppState, id: &str) -> Result<String, AdminError> {
        Ok(id.to_owned())
    }

    /// Get the routes for this admin module.
    fn get_routes() -> Router<AppState>
    where
        Self: Sized,
    {
        Router::new()
            .route("/", get(admin_list::<Self>))
            .route(
                "/{item_id}",
                get(admin_item_edit::<Self>).post(admin_item_edit_post::<Self>),
            )
            .route(
                "/{item_id}/delete",
                axum::routing::get(admin_item_delete_confirm::<Self>)
                    .post(admin_item_delete::<Self>),
            )
            .route(
                "/new",
                get(admin_item_new::<Self>).post(admin_item_add_post::<Self>),
            )
            .merge(Self::get_extra_routes())
    }

    /// Add module-specific routes beneath this module's admin URL.
    fn get_extra_routes() -> Router<AppState> {
        Router::new()
    }

    /// Return links to actions available on an edit form.
    fn get_form_actions(_item_id: Option<&str>) -> Vec<AdminFormAction> {
        vec![]
    }

    async fn get_list(state: &AppState, request: &Request) -> Result<Vec<Value>, AdminError>;

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(None)
    }

    async fn get_edit_form(
        _state: &AppState,
        _id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        Ok(None)
    }
}
