use std::convert::Infallible;

use axum::{extract::FromRequestParts, http::request::Parts, Router};
use serde_json::Value;

use crate::state::AppState;

/// The authenticated administrator performing an admin request.
///
/// Host integrations insert this value into request extensions. The admin
/// framework falls back to a non-superuser actor when it is absent, so modules
/// that enforce superuser-only operations fail closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdminActor {
    /// Stable identifier for the authenticated user, when known.
    pub user_id: Option<uuid::Uuid>,
    /// Whether the actor can enter the admin site at all.
    pub is_admin: bool,
    /// Whether the actor is a superuser.
    pub is_superuser: bool,
}

impl<S> FromRequestParts<S> for AdminActor
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(parts
            .extensions
            .get::<AdminActor>()
            .copied()
            .unwrap_or_default())
    }
}

fn audit_actor_id(actor: AdminActor) -> String {
    actor
        .user_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn audit_target_id(target: Option<&str>) -> &str {
    target.unwrap_or("-")
}

/// Record a successful administrative mutation.
///
/// Events use the `lahak::audit` tracing target. They intentionally contain
/// identifiers and action metadata only; never log passwords, tokens, or
/// password hashes here.
pub fn audit_admin_success(action: &str, model: &str, target: Option<&str>, actor: AdminActor) {
    let actor_id = audit_actor_id(actor);
    tracing::info!(
        target: "lahak::audit",
        action = %action,
        model = %model,
        target_id = %audit_target_id(target),
        actor_id = %actor_id,
        actor_admin = actor.is_admin,
        actor_superuser = actor.is_superuser,
        outcome = "success",
        "administrative action"
    );
}

/// Record an administrative action rejected by authorization.
pub fn audit_admin_denied(action: &str, model: &str, target: Option<&str>, actor: AdminActor) {
    let actor_id = audit_actor_id(actor);
    tracing::warn!(
        target: "lahak::audit",
        action = %action,
        model = %model,
        target_id = %audit_target_id(target),
        actor_id = %actor_id,
        actor_admin = actor.is_admin,
        actor_superuser = actor.is_superuser,
        outcome = "denied",
        "administrative action denied"
    );
}

/// Record an administrative mutation that passed authorization but failed.
pub fn audit_admin_failure(action: &str, model: &str, target: Option<&str>, actor: AdminActor) {
    let actor_id = audit_actor_id(actor);
    tracing::warn!(
        target: "lahak::audit",
        action = %action,
        model = %model,
        target_id = %audit_target_id(target),
        actor_id = %actor_id,
        actor_admin = actor.is_admin,
        actor_superuser = actor.is_superuser,
        outcome = "failure",
        "administrative action failed"
    );
}

/// Static metadata for an admin module (URLs, labels, and list columns).
pub struct AdminMeta {
    /// Stable model identifier used in route names and permissions.
    pub model_name: &'static str,
    /// Singular display name.
    pub verbose_name: &'static str,
    /// Plural display name.
    pub verbose_name_plural: &'static str,
    /// Dashboard group title.
    pub group_title: &'static str,
    /// Row columns shown on the list page.
    pub list_columns: &'static [&'static str],
    /// Row field containing the object identifier.
    pub id_column_name: &'static str,
    /// Column indexes that link to the object's edit page.
    pub link_column_indexes: &'static [usize],
}

impl AdminMeta {
    /// Create metadata for a standard CRUD module.
    ///
    /// Prefer [`AdminMeta::builder`] to name the required fields at the call
    /// site. This constructor remains available as a shorthand.
    pub const fn new(
        model_name: &'static str,
        verbose_name: &'static str,
        verbose_name_plural: &'static str,
        group_title: &'static str,
        list_columns: &'static [&'static str],
    ) -> Self {
        Self::builder(model_name)
            .verbose_name(verbose_name)
            .verbose_name_plural(verbose_name_plural)
            .group_title(group_title)
            .list_columns(list_columns)
            .build()
    }

    /// Start building metadata for a standard CRUD module.
    ///
    /// Required fields are set with [`AdminMetaBuilder::verbose_name`],
    /// [`AdminMetaBuilder::verbose_name_plural`],
    /// [`AdminMetaBuilder::group_title`], and
    /// [`AdminMetaBuilder::list_columns`]. The builder can be used in a
    /// `const` item:
    ///
    /// ```
    /// use lahak_core::admin::AdminMeta;
    ///
    /// const POST_META: AdminMeta = AdminMeta::builder("post")
    ///     .verbose_name("Post")
    ///     .verbose_name_plural("Posts")
    ///     .group_title("Content")
    ///     .list_columns(&["title", "status"])
    ///     .id_column("slug")
    ///     .link_columns(&[0, 1])
    ///     .build();
    /// # assert_eq!(POST_META.id_column_name, "slug");
    /// ```
    pub const fn builder(model_name: &'static str) -> AdminMetaBuilder<false, false, false, false> {
        AdminMetaBuilder {
            meta: Self {
                model_name,
                verbose_name: "",
                verbose_name_plural: "",
                group_title: "",
                list_columns: &[],
                id_column_name: "id",
                link_column_indexes: &[0],
            },
            _stage: std::marker::PhantomData,
        }
    }

    /// Return the row value used as the object link target.
    pub fn link_value<'a>(&self, row: &'a Value) -> Option<&'a str> {
        row.get(self.id_column_name).and_then(Value::as_str)
    }

    /// Return the Fluent message ID for a list column header.
    ///
    /// Column keys use snake_case because they also index into list rows, while
    /// Fluent message IDs conventionally use kebab-case.
    pub fn column_text_id(&self, column: &str) -> String {
        column.replace('_', "-")
    }
}

/// Const builder for [`AdminMeta`].
///
/// The const generic stage parameters track which required fields have been
/// set. [`AdminMetaBuilder::build`] is only available once all four are `true`.
#[must_use = "builders do nothing unless built"]
pub struct AdminMetaBuilder<
    const VERBOSE: bool,
    const PLURAL: bool,
    const GROUP: bool,
    const COLUMNS: bool,
> {
    meta: AdminMeta,
    _stage: std::marker::PhantomData<()>,
}

impl<const VERBOSE: bool, const PLURAL: bool, const GROUP: bool, const COLUMNS: bool>
    AdminMetaBuilder<VERBOSE, PLURAL, GROUP, COLUMNS>
{
    /// Set the singular display name.
    pub const fn verbose_name(
        mut self,
        verbose_name: &'static str,
    ) -> AdminMetaBuilder<true, PLURAL, GROUP, COLUMNS> {
        self.meta.verbose_name = verbose_name;
        AdminMetaBuilder {
            meta: self.meta,
            _stage: std::marker::PhantomData,
        }
    }

    /// Set the plural display name.
    pub const fn verbose_name_plural(
        mut self,
        verbose_name_plural: &'static str,
    ) -> AdminMetaBuilder<VERBOSE, true, GROUP, COLUMNS> {
        self.meta.verbose_name_plural = verbose_name_plural;
        AdminMetaBuilder {
            meta: self.meta,
            _stage: std::marker::PhantomData,
        }
    }

    /// Set the dashboard group title.
    pub const fn group_title(
        mut self,
        group_title: &'static str,
    ) -> AdminMetaBuilder<VERBOSE, PLURAL, true, COLUMNS> {
        self.meta.group_title = group_title;
        AdminMetaBuilder {
            meta: self.meta,
            _stage: std::marker::PhantomData,
        }
    }

    /// Set the row columns shown on the list page.
    pub const fn list_columns(
        mut self,
        list_columns: &'static [&'static str],
    ) -> AdminMetaBuilder<VERBOSE, PLURAL, GROUP, true> {
        self.meta.list_columns = list_columns;
        AdminMetaBuilder {
            meta: self.meta,
            _stage: std::marker::PhantomData,
        }
    }

    /// Set the row field containing the object identifier.
    ///
    /// Defaults to `id`.
    pub const fn id_column(mut self, id_column_name: &'static str) -> Self {
        self.meta.id_column_name = id_column_name;
        self
    }

    /// Set the column indexes that link to the object's edit page.
    ///
    /// Defaults to `&[0]`.
    pub const fn link_columns(mut self, link_column_indexes: &'static [usize]) -> Self {
        self.meta.link_column_indexes = link_column_indexes;
        self
    }
}

impl AdminMetaBuilder<true, true, true, true> {
    /// Finish building the metadata.
    pub const fn build(self) -> AdminMeta {
        self.meta
    }
}

#[cfg(test)]
mod tests {
    use super::AdminMeta;

    const META: AdminMeta = AdminMeta::builder("item")
        .verbose_name("Item")
        .verbose_name_plural("Items")
        .group_title("Content")
        .list_columns(&["username", "is_active"])
        .build();

    #[test]
    fn permission_audit_actions_are_stable() {
        assert_eq!(
            super::AdminPermission::Any.audit_action(),
            "admin.authorize.any"
        );
        assert_eq!(
            super::AdminPermission::Add.audit_action(),
            "admin.authorize.add"
        );
        assert_eq!(
            super::AdminPermission::Change.audit_action(),
            "admin.authorize.change"
        );
        assert_eq!(
            super::AdminPermission::Delete.audit_action(),
            "admin.authorize.delete"
        );
        assert_eq!(
            super::AdminPermission::View.audit_action(),
            "admin.authorize.view"
        );
    }

    #[test]
    fn column_text_ids_use_kebab_case() {
        assert_eq!(META.column_text_id("username"), "username");
        assert_eq!(META.column_text_id("is_active"), "is-active");
        assert_eq!(META.column_text_id("created_at"), "created-at");
    }

    #[test]
    fn builder_defaults_and_overrides() {
        const DEFAULT_META: AdminMeta = AdminMeta::builder("item")
            .verbose_name("Item")
            .verbose_name_plural("Items")
            .group_title("Content")
            .list_columns(&["username"])
            .build();
        assert_eq!(DEFAULT_META.id_column_name, "id");
        assert_eq!(DEFAULT_META.link_column_indexes, &[0]);

        const CUSTOM_META: AdminMeta = AdminMeta::builder("item")
            .list_columns(&["username", "name"])
            .id_column("slug")
            .group_title("Content")
            .verbose_name_plural("Items")
            .verbose_name("Item")
            .link_columns(&[0, 1])
            .build();
        assert_eq!(CUSTOM_META.id_column_name, "slug");
        assert_eq!(CUSTOM_META.link_column_indexes, &[0, 1]);
    }
}

/// Storage-neutral summary of an admin module's list configuration.
///
/// Custom admin modules may return `None`; the built-in CRUD adapter provides
/// this automatically so project checks can validate list settings without
/// depending on a particular storage backend.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdminListSummary {
    /// Effective rows per page.
    pub per_page: usize,
    /// Columns the user may sort by.
    pub sortable_columns: &'static [&'static str],
    /// Default ordering directives.
    pub default_ordering: &'static [&'static str],
    /// Keys of configured filters.
    pub filter_keys: Vec<&'static str>,
    /// Field used for the date hierarchy.
    pub date_hierarchy: Option<&'static str>,
    /// Columns included in search.
    pub search_columns: &'static [&'static str],
}

/// Build the route name for a standard admin action.
///
/// Admin routes use the `admin:{model}_{action}` convention, for example
/// `admin:user_change`.
pub fn admin_route_name(model: &str, action: &str) -> String {
    format!("admin:{model}_{action}")
}

/// The name of the admin index route.
pub const ADMIN_INDEX_ROUTE: &str = "admin:index";

/// A mounted admin module. Implementations provide their metadata and complete
/// router, including any module-specific routes.
pub trait AdminModule: Send + Sync + 'static {
    /// Return the module's static admin metadata.
    fn metadata(&self) -> &'static AdminMeta;

    /// Return the module's mounted router.
    fn routes(&self) -> Router<AppState>;

    /// Return list configuration for project checks, when applicable.
    fn list_summary(&self) -> Option<AdminListSummary> {
        None
    }

    /// Return names for module-specific routes.
    ///
    /// Paths are relative to the module's admin URL and use Axum's path syntax.
    /// The host namespaces them as `admin:{model}_{name}`.
    fn named_routes(&self) -> Vec<crate::urls::NamedRoute> {
        Vec::new()
    }
}

/// One permission checked by the admin framework.
#[derive(Clone, Copy, Debug)]
pub enum AdminPermission {
    /// Access to the admin site.
    Any,
    /// Permission to add items.
    Add,
    /// Permission to change items.
    Change,
    /// Permission to delete items.
    Delete,
    /// Permission to view items.
    View,
}

impl AdminPermission {
    /// Stable audit action name for authorization failures.
    pub const fn audit_action(self) -> &'static str {
        match self {
            Self::Any => "admin.authorize.any",
            Self::Add => "admin.authorize.add",
            Self::Change => "admin.authorize.change",
            Self::Delete => "admin.authorize.delete",
            Self::View => "admin.authorize.view",
        }
    }
}

/// Host-provided authorization used by the reusable admin CRUD handlers.
#[async_trait::async_trait]
pub trait AdminAuthorizer: Send + Sync + 'static {
    /// Authorize one admin operation for the current request.
    async fn is_allowed(
        &self,
        parts: &mut Parts,
        state: &AppState,
        model_name: &str,
        permission: AdminPermission,
    ) -> bool;
}
