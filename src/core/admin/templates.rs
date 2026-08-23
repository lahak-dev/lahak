use crate::fluent_args;
use std::collections::HashMap;

use askama::{DynTemplate, Template};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::core::{
    admin::module::{AdminFormAction, AdminMeta},
    extractors::TemplateMeta,
};

pub struct DynTemplatePage(pub Box<dyn DynTemplate + Send>);

impl IntoResponse for DynTemplatePage {
    fn into_response(self) -> Response {
        match self.0.dyn_render() {
            Ok(body) => ([(header::CONTENT_TYPE, "text/html")], body).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Template rendering error: {e}"),
            )
                .into_response(),
        }
    }
}

/// Template for the index page
#[derive(Template, TemplateResponse)]
#[template(path = "admin/index.html")]
pub struct AdminIndexTemplate {
    pub meta: TemplateMeta,
    pub grouped_admins: HashMap<&'static str, Vec<&'static AdminMeta>>,
    pub admin_url: String,
}

/// Template for a specific admin module index (usually listing items)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_index.html")]
pub struct AdminModelIndexTemplate {
    pub meta: TemplateMeta,
    pub admin_meta: &'static AdminMeta,
    pub rows: Vec<Value>,
    pub breadcrumbs: Vec<(String, String)>,
    pub can_add: bool,
}

/// Template for admin item form (create/edit)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_form.html")]
pub struct AdminModelFormTemplate {
    pub meta: TemplateMeta,
    pub form: Option<Box<dyn crate::core::forms::LahakForm>>,
    pub is_edit: bool,
    pub item_id: Option<String>,
    pub action_desc: String,
    pub breadcrumbs: Vec<(String, String)>,
    pub actions: Vec<AdminFormAction>,
}
