use lahak_core::i18n_args;
use std::collections::HashMap;

use askama::Template;
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::admin::history::HistoryPaginationView;
use crate::admin::list::ListView;
use crate::admin::module::AdminFormAction;
use lahak_core::admin::AdminMeta;
use lahak_core::extractors::TemplateMeta;
use lahak_core::i18n;
use lahak_core::urls;

/// One model link on the admin dashboard.
pub struct AdminModelLink {
    pub meta: &'static AdminMeta,
    pub url: String,
}

/// One entry in the dashboard's recent-actions list.
pub struct RecentActionView {
    pub object_repr: String,
    pub model_label: String,
    pub url: Option<String>,
    pub is_addition: bool,
    pub is_change: bool,
    pub is_deletion: bool,
    pub action_label: String,
}

/// Template for the index page
#[derive(Template, TemplateResponse)]
#[template(path = "admin/index.html")]
pub struct AdminIndexTemplate {
    pub meta: TemplateMeta,
    pub grouped_admins: HashMap<&'static str, Vec<AdminModelLink>>,
    pub recent_actions: Vec<RecentActionView>,
    pub history_enabled: bool,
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
    pub add_url: String,
    pub change_route: String,
    pub list: ListView,
}

/// One rendered section of an admin form.
///
/// Fields are pre-rendered to HTML because the template's form is stored as a
/// boxed trait object; borrowing its bound fields into the template would make
/// the template struct self-referential.
pub struct AdminFormSection {
    pub title: Option<String>,
    pub description: Option<String>,
    pub fields: Vec<String>,
}

/// Template for admin item form (create/edit)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_form.html")]
pub struct AdminModelFormTemplate {
    pub meta: TemplateMeta,
    pub form: Option<Box<dyn lahak_core::forms::LahakForm>>,
    pub sections: Vec<AdminFormSection>,
    pub is_edit: bool,
    pub item_id: Option<String>,
    pub action_desc: String,
    pub breadcrumbs: Vec<(String, String)>,
    pub actions: Vec<AdminFormAction>,
    pub can_delete: bool,
    pub authentication_token: String,
    pub next_query: String,
    pub history_url: Option<String>,
    pub delete_url: Option<String>,
}

/// One row in an object's history table.
pub struct AdminHistoryEntryView {
    pub action_time: String,
    pub username: String,
    pub action_label: String,
}

/// Per-object change history page.
#[derive(Template, TemplateResponse)]
#[template(path = "admin/object_history.html")]
pub struct AdminHistoryTemplate {
    pub meta: TemplateMeta,
    pub breadcrumbs: Vec<(String, String)>,
    pub title: String,
    pub entries: Vec<AdminHistoryEntryView>,
    pub pagination: HistoryPaginationView,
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
