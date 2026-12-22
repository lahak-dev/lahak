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
    /// Module metadata for the linked model.
    pub meta: &'static AdminMeta,
    /// URL of the model's list page.
    pub url: String,
}

/// One entry in the dashboard's recent-actions list.
pub struct RecentActionView {
    /// Display representation of the affected object.
    pub object_repr: String,
    /// Localized model label.
    pub model_label: String,
    /// URL of the affected object, when it still exists.
    pub url: Option<String>,
    /// Whether the action created the object.
    pub is_addition: bool,
    /// Whether the action changed the object.
    pub is_change: bool,
    /// Whether the action deleted the object.
    pub is_deletion: bool,
    /// Localized action label.
    pub action_label: String,
}

/// Template for the index page
#[derive(Template, TemplateResponse)]
#[template(path = "admin/index.html")]
pub struct AdminIndexTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Admin modules grouped by application label.
    pub grouped_admins: HashMap<&'static str, Vec<AdminModelLink>>,
    /// Recent admin operations.
    pub recent_actions: Vec<RecentActionView>,
    /// Whether operation history is available.
    pub history_enabled: bool,
}

/// Template for a specific admin module index (usually listing items)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_index.html")]
pub struct AdminModelIndexTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Module metadata for the listed model.
    pub admin_meta: &'static AdminMeta,
    /// Rows on the current page.
    pub rows: Vec<Value>,
    /// Breadcrumb `(label, url)` pairs.
    pub breadcrumbs: Vec<(String, String)>,
    /// Whether the current user may add items.
    pub can_add: bool,
    /// URL of the add page.
    pub add_url: String,
    /// Route name used to build item URLs.
    pub change_route: String,
    /// Rendered list controls and pagination.
    pub list: ListView,
}

/// Partial template for an admin module list, returned to htmx swaps.
#[derive(Template, TemplateResponse)]
#[template(path = "admin/_model_list.html")]
pub struct AdminModelListTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Module metadata for the listed model.
    pub admin_meta: &'static AdminMeta,
    /// Rows on the current page.
    pub rows: Vec<Value>,
    /// Whether the current user may add items.
    pub can_add: bool,
    /// URL of the add page.
    pub add_url: String,
    /// Route name used to build item URLs.
    pub change_route: String,
    /// Rendered list controls and pagination.
    pub list: ListView,
}

/// One rendered section of an admin form.
///
/// Fields are pre-rendered to HTML because the template's form is stored as a
/// boxed trait object; borrowing its bound fields into the template would make
/// the template struct self-referential.
pub struct AdminFormSection {
    /// Optional localized section title.
    pub title: Option<String>,
    /// Optional localized section description.
    pub description: Option<String>,
    /// Pre-rendered field HTML.
    pub fields: Vec<String>,
}

/// Template for admin item form (create/edit)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_form.html")]
pub struct AdminModelFormTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Submitted form state, when the module uses a Lahak form.
    pub form: Option<Box<dyn lahak_core::forms::LahakForm>>,
    /// Rendered form sections.
    pub sections: Vec<AdminFormSection>,
    /// Whether this is an edit form rather than an add form.
    pub is_edit: bool,
    /// Identifier of the edited item.
    pub item_id: Option<String>,
    /// Localized action description.
    pub action_desc: String,
    /// Breadcrumb `(label, url)` pairs.
    pub breadcrumbs: Vec<(String, String)>,
    /// Additional form actions contributed by the module.
    pub actions: Vec<AdminFormAction>,
    /// Whether the current user may delete the item.
    pub can_delete: bool,
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// Query string used for post-action redirects.
    pub next_query: String,
    /// URL of the item's history page, when available.
    pub history_url: Option<String>,
    /// URL of the item's public site page, when available.
    pub view_on_site_url: Option<String>,
    /// URL of the item's delete page, when allowed.
    pub delete_url: Option<String>,
    /// URL the form submits to, including any preserved `next` query.
    pub form_action_url: String,
    /// Whether to show the "Save and continue editing" button.
    pub show_save_continue: bool,
    /// Whether to show the "Save and add another" button.
    pub show_save_add_another: bool,
}

/// Partial template for an admin model form, returned to htmx swaps.
#[derive(Template, TemplateResponse)]
#[template(path = "admin/_model_form.html")]
pub struct AdminModelFormPartialTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Submitted form state, when the module uses a Lahak form.
    pub form: Option<Box<dyn lahak_core::forms::LahakForm>>,
    /// Rendered form sections.
    pub sections: Vec<AdminFormSection>,
    /// Whether this is an edit form rather than an add form.
    pub is_edit: bool,
    /// Localized action description.
    pub action_desc: String,
    /// Additional form actions contributed by the module.
    pub actions: Vec<AdminFormAction>,
    /// Whether the current user may delete the item.
    pub can_delete: bool,
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// Query string used for post-action redirects.
    pub next_query: String,
    /// URL of the item's history page, when available.
    pub history_url: Option<String>,
    /// URL of the item's public site page, when available.
    pub view_on_site_url: Option<String>,
    /// URL of the item's delete page, when allowed.
    pub delete_url: Option<String>,
    /// URL the form submits to, including any preserved `next` query.
    pub form_action_url: String,
    /// Whether to show the "Save and continue editing" button.
    pub show_save_continue: bool,
    /// Whether to show the "Save and add another" button.
    pub show_save_add_another: bool,
}

impl AdminModelFormPartialTemplate {
    /// Build the partial template from a fully rendered form template.
    pub(crate) fn from_full(template: AdminModelFormTemplate) -> Self {
        Self {
            meta: template.meta,
            form: template.form,
            sections: template.sections,
            is_edit: template.is_edit,
            action_desc: template.action_desc,
            actions: template.actions,
            can_delete: template.can_delete,
            authentication_token: template.authentication_token,
            next_query: template.next_query,
            history_url: template.history_url,
            view_on_site_url: template.view_on_site_url,
            delete_url: template.delete_url,
            form_action_url: template.form_action_url,
            show_save_continue: template.show_save_continue,
            show_save_add_another: template.show_save_add_another,
        }
    }
}

/// One row in an object's history table.
pub struct AdminHistoryEntryView {
    /// Formatted time of the operation.
    pub action_time: String,
    /// Username of the administrator.
    pub username: String,
    /// Localized action label.
    pub action_label: String,
}

/// Per-object change history page.
#[derive(Template, TemplateResponse)]
#[template(path = "admin/object_history.html")]
pub struct AdminHistoryTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Breadcrumb `(label, url)` pairs.
    pub breadcrumbs: Vec<(String, String)>,
    /// Localized page title.
    pub title: String,
    /// History entries on the current page.
    pub entries: Vec<AdminHistoryEntryView>,
    /// Pagination state for the history page.
    pub pagination: HistoryPaginationView,
}

/// Partial template for an object's change history, returned to htmx swaps.
#[derive(Template, TemplateResponse)]
#[template(path = "admin/_object_history.html")]
pub struct AdminHistoryPartialTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Localized page title.
    pub title: String,
    /// History entries on the current page.
    pub entries: Vec<AdminHistoryEntryView>,
    /// Pagination state for the history page.
    pub pagination: HistoryPaginationView,
}

/// Confirmation page shown before an admin item is deleted.
#[derive(Template, TemplateResponse)]
#[template(path = "admin/delete_confirmation.html")]
pub struct AdminDeleteConfirmationTemplate {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Localized model name.
    pub model_name: String,
    /// Display representation of the item to delete.
    pub item_name: String,
    /// Breadcrumb `(label, url)` pairs.
    pub breadcrumbs: Vec<(String, String)>,
    /// CSRF token submitted with the confirmation form.
    pub authentication_token: String,
}
