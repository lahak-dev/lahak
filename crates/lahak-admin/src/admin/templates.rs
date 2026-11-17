use lahak_core::i18n_args;
use std::collections::HashMap;

use askama::Template;
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::admin::list::ListView;
use crate::admin::module::AdminFormAction;
use lahak_core::i18n;
use lahak_core::{admin::AdminMeta, extractors::TemplateMeta};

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
    pub list: ListView,
}

/// Template for admin item form (create/edit)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_form.html")]
pub struct AdminModelFormTemplate {
    pub meta: TemplateMeta,
    pub form: Option<Box<dyn lahak_core::forms::LahakForm>>,
    pub is_edit: bool,
    pub item_id: Option<String>,
    pub action_desc: String,
    pub breadcrumbs: Vec<(String, String)>,
    pub actions: Vec<AdminFormAction>,
    pub can_delete: bool,
    pub authentication_token: String,
    pub cancel_url: String,
    pub next_query: String,
}

/// Confirmation page shown before an admin item is deleted.
#[derive(Template, TemplateResponse)]
#[template(path = "admin/delete_confirmation.html")]
pub struct AdminDeleteConfirmationTemplate {
    pub meta: TemplateMeta,
    pub model_name: String,
    pub item_name: String,
    pub breadcrumbs: Vec<(String, String)>,
    pub authentication_token: String,
}
