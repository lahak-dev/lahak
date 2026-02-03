use std::sync::Arc;

use askama::DynTemplate;
use axum::body::Bytes;
use axum::extract::Request;
use axum::routing::get;
use axum::Router;
use serde_json::Value;

use crate::core::{extractors::TemplateMeta, forms::LahakForm, state::AppState};

use super::errors::AdminError;
use super::routes::{
    admin_item_add_post, admin_item_edit, admin_item_edit_post, admin_item_new, admin_list,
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

pub enum FormSource {
    Empty,
    FromRequest(Bytes),
    FromInstance(String),
}

/// Data passed to [AdminModule::get_index_template] for rendering the list page.
pub struct AdminListContext {
    pub meta: TemplateMeta,
    pub admin_module: Arc<dyn AdminModule>,
    pub rows: Vec<Value>,
    pub breadcrumbs: Vec<(String, String)>,
    pub can_add: bool,
}

/// Data passed to form template methods for rendering add/edit pages.
pub struct AdminFormContext {
    pub meta: TemplateMeta,
    pub form: Option<Box<dyn LahakForm>>,
    pub is_edit: bool,
    pub item_id: Option<String>,
    pub action_desc: String,
    pub breadcrumbs: Vec<(String, String)>,
}

/// Admin form that knows how to persist itself.
#[async_trait::async_trait]
pub trait AdminForm: LahakForm {
    async fn submit(&self, state: &AppState, id: Option<&str>) -> Result<String, AdminError>;
}

#[async_trait::async_trait]
pub trait AdminModule: Send + Sync {
    fn meta(&self) -> &AdminMeta;

    /// Get the routes for this admin module.
    fn get_routes(&self) -> Router<AppState> {
        Router::new()
            .route("/", get(admin_list))
            .route(
                "/{item_id}",
                get(admin_item_edit).post(admin_item_edit_post),
            )
            .route(
                "/{item_id}/delete",
                get(admin_item_edit).post(admin_item_edit_post),
            )
            .route("/new", get(admin_item_new).post(admin_item_add_post))
    }

    async fn get_list(&self, state: &AppState, request: &Request)
        -> Result<Vec<Value>, AdminError>;

    async fn get_form(
        &self,
        _state: &AppState,
        _source: FormSource,
    ) -> Result<Option<Box<dyn AdminForm>>, AdminError> {
        Ok(None)
    }

    async fn get_add_form(
        &self,
        state: &AppState,
        source: FormSource,
    ) -> Result<Option<Box<dyn AdminForm>>, AdminError> {
        self.get_form(state, source).await
    }

    async fn get_index_template(
        &self,
        ctx: AdminListContext,
    ) -> Result<Box<dyn DynTemplate + Send>, AdminError> {
        use super::templates::AdminModelIndexTemplate;

        Ok(Box::new(AdminModelIndexTemplate {
            meta: ctx.meta,
            admin_model: ctx.admin_module,
            rows: ctx.rows,
            breadcrumbs: ctx.breadcrumbs,
            can_add: ctx.can_add,
        }))
    }

    async fn get_add_form_template(
        &self,
        ctx: AdminFormContext,
    ) -> Result<Box<dyn DynTemplate + Send>, AdminError> {
        use super::templates::AdminModelFormTemplate;

        Ok(Box::new(AdminModelFormTemplate {
            meta: ctx.meta,
            form: ctx.form,
            is_edit: ctx.is_edit,
            item_id: ctx.item_id,
            action_desc: ctx.action_desc,
            breadcrumbs: ctx.breadcrumbs,
        }))
    }

    async fn get_edit_form_template(
        &self,
        ctx: AdminFormContext,
    ) -> Result<Box<dyn DynTemplate + Send>, AdminError> {
        self.get_add_form_template(ctx).await
    }
}
