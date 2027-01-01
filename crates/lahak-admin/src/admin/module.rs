use axum::extract::Request;
use axum::http::request::Parts;
use axum::routing::get;
use axum::Router;
use serde::de::DeserializeOwned;

use lahak_core::{
    admin::{AdminActor, AdminMeta},
    extractors::TemplateMeta,
    forms::{BoundField, CsrfProtected, LahakForm},
    state::AppState,
    urls::{NamedRoute, Url},
};

use super::errors::AdminError;
use super::list::{
    AdminListConfig, AdminListFilter, DateHierarchyOptions, DateSelection, FilterOption, ListPage,
    ListQuery,
};
use super::routes::{
    admin_item_add_post, admin_item_delete, admin_item_delete_confirm, admin_item_edit,
    admin_item_edit_post, admin_item_history, admin_item_new, admin_list,
};

/// Data passed to form template methods for rendering add/edit pages.
pub struct AdminFormContext<F: LahakForm> {
    /// Request template metadata.
    pub meta: TemplateMeta,
    /// Form state, when the module uses a Lahak form.
    pub form: Option<F>,
    /// Whether this is an edit form rather than an add form.
    pub is_edit: bool,
    /// Identifier of the edited item.
    pub item_id: Option<String>,
    /// Localized action description.
    pub action_desc: String,
    /// Breadcrumb `(label, url)` pairs.
    pub breadcrumbs: Vec<(String, String)>,
    /// Whether the current user may delete the item.
    pub can_delete: bool,
}

/// A titled group of admin form fields, mirroring Django's `fieldsets`.
///
/// Titles and descriptions are Fluent message IDs. An empty slice returned from
/// [`AdminCrudModule::fieldsets`] keeps the flat form layout.
#[derive(Clone, Copy, Debug)]
pub struct AdminFieldset {
    /// Fluent message ID used as the section title.
    pub title: Option<&'static str>,
    /// Fluent message ID used as the section description.
    pub description: Option<&'static str>,
    /// Extra CSS classes applied to the section.
    pub classes: &'static [&'static str],
    /// Form field names rendered in the section.
    pub fields: &'static [&'static str],
}

impl AdminFieldset {
    /// Create an untitled fieldset, or one titled by a Fluent message ID.
    pub const fn new(title: Option<&'static str>) -> Self {
        Self {
            title,
            description: None,
            classes: &[],
            fields: &[],
        }
    }

    /// Set the section description as a Fluent message ID.
    pub const fn description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    /// Set extra CSS classes for the section.
    pub const fn classes(mut self, classes: &'static [&'static str]) -> Self {
        self.classes = classes;
        self
    }

    /// Set the form fields rendered in the section.
    pub const fn fields(mut self, fields: &'static [&'static str]) -> Self {
        self.fields = fields;
        self
    }
}

/// A link displayed alongside the standard admin form buttons.
pub struct AdminFormAction {
    /// Fluent message ID used as the action label.
    pub label: &'static str,
    /// Target URL.
    pub url: String,
}

impl AdminFormAction {
    /// Create a form action link.
    pub fn new(label: &'static str, url: impl Into<String>) -> Self {
        Self {
            label,
            url: url.into(),
        }
    }
}

/// Result of persisting an admin form.
///
/// `object_id` is used to link history entries back to the affected object. It
/// is optional so custom modules that do not expose an identifier still work;
/// built-in forms return the created or updated ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminSubmitResult {
    /// Identifier of the created or updated object.
    pub object_id: Option<String>,
    /// Display representation of the affected object.
    pub object_repr: String,
}

impl AdminSubmitResult {
    /// Record a successful creation.
    pub fn created(id: impl Into<String>, repr: impl Into<String>) -> Self {
        Self {
            object_id: Some(id.into()),
            object_repr: repr.into(),
        }
    }

    /// Record a successful update.
    pub fn updated(id: impl Into<String>, repr: impl Into<String>) -> Self {
        Self {
            object_id: Some(id.into()),
            object_repr: repr.into(),
        }
    }

    /// A result for modules that cannot provide an object identifier.
    pub fn without_id(repr: impl Into<String>) -> Self {
        Self {
            object_id: None,
            object_repr: repr.into(),
        }
    }
}

/// Admin form that knows how to persist itself.
#[async_trait::async_trait]
pub trait AdminForm: LahakForm + CsrfProtected + Sync {
    /// Persist the submitted form and return the affected object.
    async fn submit(
        &self,
        state: &AppState,
        id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError>;

    /// Authorize the submitted form for the current actor.
    ///
    /// The default allows the request. Modules that expose privileged fields,
    /// such as superuser flags or group permissions, must override this and
    /// fail closed for actors that may not grant them.
    async fn authorize(
        &self,
        _state: &AppState,
        _actor: AdminActor,
        _id: Option<&str>,
    ) -> Result<(), AdminError> {
        Ok(())
    }

    /// Populate dynamic data before validation.
    ///
    /// `id` is the item being edited, or `None` on the add page. It lets forms
    /// rebuild item-specific values such as read-only displays or links when a
    /// submitted form is redisplayed with errors. `meta` exposes the request's
    /// language for localized formatting; it is built from the validated
    /// request parts and carries no CSRF token.
    async fn prepare(
        &mut self,
        _state: &AppState,
        _meta: &TemplateMeta,
        _id: Option<&str>,
    ) -> Result<(), AdminError> {
        Ok(())
    }
}

/// A form placeholder for admin modules that manage data without a Lahak form.
#[derive(Default, serde::Deserialize, validator::Validate)]
pub struct NoAdminForm {
    #[serde(skip)]
    _private: (),
}

impl LahakForm for NoAdminForm {
    fn fields(&self) -> Vec<BoundField<'_>> {
        vec![]
    }

    fn add_error_to_field(
        &mut self,
        _field: &str,
        _error: &validator::ValidationError,
    ) -> Result<(), String> {
        Err("NoAdminForm has no fields".into())
    }

    fn errors(&self) -> Option<&lahak_core::forms::FormErrors> {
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
    async fn submit(
        &self,
        _state: &AppState,
        _id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        Err(AdminError::Message(
            "No form handler for this module".into(),
        ))
    }
}

/// A typed CRUD admin module backed by a model and its forms.
#[async_trait::async_trait]
pub trait AdminCrudModule: Send + Sync + 'static {
    /// Admin metadata describing the model, permissions, and routes.
    const META: &'static AdminMeta;

    /// Declarative list behavior. The default page size is used unless a module
    /// overrides it.
    const LIST: AdminListConfig = AdminListConfig::DEFAULT;

    /// Form used on the add page.
    type AddForm: AdminForm + DeserializeOwned;
    /// Form used on the edit page.
    type EditForm: AdminForm + DeserializeOwned;

    /// Whether this module supports changing existing items.
    fn supports_change() -> bool {
        true
    }

    /// Return the public site URL for an item, when it has a public page.
    ///
    /// When this returns `Some(url)`, the edit page shows a localized "View on
    /// site" link. The default returns `None`, so no link is shown and the
    /// feature is opt-in. The hook runs only on edit pages, never on add pages.
    ///
    /// `form` is the persisted edit form loaded by [`Self::get_edit_form`] on
    /// a normal edit-page render. When the form is re-rendered after a
    /// validation error, only the submitted form is available, so `form` is
    /// `None`; return `None` or look up persisted data from `state` if a link
    /// should still be shown in that case.
    ///
    /// Build the URL from a named route using fields from the loaded form, for
    /// example:
    ///
    /// ```rust,ignore
    /// async fn view_on_site_url(
    ///     state: &AppState,
    ///     _meta: &TemplateMeta,
    ///     _id: &str,
    ///     form: Option<&Self::EditForm>,
    /// ) -> Result<Option<Url>, AdminError> {
    ///     let Some(form) = form else {
    ///         return Ok(None);
    ///     };
    ///     state
    ///         .urls
    ///         .reverse("blog:post_detail", url_args!("slug" => form.slug.as_str()))
    ///         .map(Some)
    ///         .map_err(AdminError::internal)
    /// }
    /// ```
    ///
    /// Admin requests are not language-prefixed; projects with
    /// language-prefixed public URLs can use
    /// [`TemplateMeta::reverse_for_language`] with `meta.language` when the
    /// link should use the current admin language.
    async fn view_on_site_url(
        _state: &AppState,
        _meta: &TemplateMeta,
        _id: &str,
        _form: Option<&Self::EditForm>,
    ) -> Result<Option<Url>, AdminError> {
        Ok(None)
    }

    /// Whether this module implements deletion for existing items.
    fn supports_delete() -> bool {
        true
    }

    /// Authorize opening the edit page for an item.
    ///
    /// Modules that must hide privileged objects from some actors override this
    /// hook. It complements [`AdminForm::authorize`], which protects the
    /// submitted values.
    async fn authorize_edit(
        _state: &AppState,
        _actor: AdminActor,
        _id: &str,
    ) -> Result<(), AdminError> {
        Ok(())
    }

    /// Authorize viewing an item and its history.
    ///
    /// The default delegates to [`Self::authorize_edit`] so object-level
    /// restrictions also protect read-only history pages.
    async fn authorize_view(
        state: &AppState,
        actor: AdminActor,
        id: &str,
    ) -> Result<(), AdminError> {
        Self::authorize_edit(state, actor, id).await
    }

    /// Authorize deleting an item for the current actor.
    ///
    /// Modules that must protect privileged objects override this hook. It is
    /// called for both the delete confirmation page and the delete request.
    async fn authorize_delete(
        _state: &AppState,
        _actor: AdminActor,
        _id: &str,
    ) -> Result<(), AdminError> {
        Ok(())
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
            .route("/{item_id}/history", get(admin_item_history::<Self>))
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

    /// Name module-specific routes.
    ///
    /// Paths are relative to `/{model_name}`. The host exposes them as
    /// `admin:{model_name}_{name}`.
    fn named_routes() -> Vec<NamedRoute> {
        Vec::new()
    }

    /// Return links to actions available on an edit form.
    fn get_form_actions(_item_id: Option<&str>) -> Vec<AdminFormAction> {
        vec![]
    }

    /// Return titled sections for the add or edit form.
    ///
    /// Field names refer to the rendered form fields, not database columns.
    /// Fields omitted from every section are appended to an untitled section,
    /// so a stale configuration cannot silently hide a field.
    fn fieldsets(_is_add: bool) -> &'static [AdminFieldset] {
        &[]
    }

    /// Return one page of rows and the total number of matching rows.
    ///
    /// Modules should count matching rows first and clamp `query.offset()` to
    /// the total before fetching, so hostile page numbers cannot trigger a
    /// huge backend scan. `request` remains available for request-specific
    /// scoping such as tenant or permission checks.
    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        request: &Request,
    ) -> Result<ListPage, AdminError>;

    /// Return the options for a dynamic list filter.
    ///
    /// Static boolean and choice filters do not call this method. A dynamic
    /// filter with no options is omitted from the list page.
    async fn get_list_filter_options(
        _state: &AppState,
        _filter: &'static AdminListFilter,
        _request: &Parts,
    ) -> Result<Vec<FilterOption>, AdminError> {
        Ok(Vec::new())
    }

    /// Return year/month/day buckets for the configured date hierarchy.
    ///
    /// `selection` is the currently selected bucket. Return years when there
    /// is no selection, months when a year is selected, and days when a month
    /// is selected.
    async fn get_date_hierarchy(
        _state: &AppState,
        _field: &'static str,
        _selection: Option<&DateSelection>,
        _request: &Parts,
    ) -> Result<DateHierarchyOptions, AdminError> {
        Ok(DateHierarchyOptions::default())
    }

    /// Build the initial form for the add page.
    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(None)
    }

    /// Build the initial form for editing an item.
    ///
    /// `meta` exposes the request's language for localized formatting.
    async fn get_edit_form(
        _state: &AppState,
        _meta: &TemplateMeta,
        _id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        Ok(None)
    }
}
