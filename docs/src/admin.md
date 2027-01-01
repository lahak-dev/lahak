# Admin

`lahak-admin` provides a reusable admin site: an index of registered modules,
list pages, and the standard add, edit, and delete-confirmation flows. It does
not infer database models or perform persistence automatically. Apps contribute
admin modules through `AppRegistration`; the host assembles one `AdminSite`,
mounts it, and applies the site-wide access gate.

CRUD modules implement the typed `AdminCrudModule` trait and are registered
through the `crud::<T>()` adapter. Custom admin pages can implement the
object-safe `AdminModule` trait directly.

## Register an admin app

Register modules alongside the app's other contributions. Apps do not construct
admin routes or install the site-wide predicate:

```rust,ignore
use lahak::admin::crud;
use lahak::core::app::AppRegistration;

pub fn register() -> AppRegistration {
    AppRegistration::new("blog", "/blog", axum::Router::new())
        .with_admin_module(crud::<PostAdmin>())
        .with_admin_module(crud::<CategoryAdmin>())
        .with_model_permissions(["post", "category"])
}
```

The host mounts all contributed modules at the configured admin URL and applies
the site-wide access gate. With the built-in auth integration, anonymous users
are redirected to login and only admin users or superusers can enter. The admin
assets and translations are provided by the host's `lahak-admin` integration.

The admin site owns its layout, stylesheets, and any scripts it needs. It
serves them under `/static/admin/` from `lahak-admin`, independently of the
site's `/css`, `/js`, and `/static/<app-id>/` assets. Customizing site templates
or site assets therefore does not affect the admin site.

The host also layers an `Arc<dyn AdminAuthorizer>` on the site routes; the
built-in auth integration supplies `AuthAdminAuthorizer`.

The `lahak-auth` integration bundles this wiring behind its `admin` feature.
`lahak::server::build_application` — and therefore `lahak::run!` — merges the
admin router automatically when the `admin` feature is enabled:

```rust,ignore
fn main() -> Result<(), lahak::Error> {
    lahak::run!(my_app::register_apps)
}
```

Custom hosts that assemble their own router can call
`lahak::auth::admin::mount_admin(settings, &registrations)` and merge the
returned router before building their trailing-slash middleware. `mount_admin`
builds the `AdminSite`, applies `AuthAdminAuthorizer`, the admin catalog, and
the `admin_guard` gate, and nests the result at
`settings.application.admin_url`. Use `mount_admin_with` to keep the gate but
resolve per-model permissions through a different authorizer, or
`mount_admin_with_history` to also supply a custom operation-history store.
`mount_admin` also supplies its named-route registry to the `admin_guard`
middleware. If you apply `admin_guard` yourself, install it with
`middleware::from_fn_with_state(urls, admin_guard)` using the host's
`UrlRegistry`.

Admin responses include `X-Robots-Tag: noindex, nofollow` so search engines do
not index the admin area. `mount_admin` applies this automatically. Hosts that
assemble their own admin router can add the
`lahak::auth::admin::add_admin_noindex` middleware to their admin routes; use
`apply_admin_noindex_headers` to set the header on an existing response.

## Access and permissions

Admin access has two levels:

1. The site-wide route gate decides who may enter the admin area. The provided
   `admin_guard` middleware (backed by `can_connect_to_admin`) accepts users
   with `is_admin` or `is_superuser` set.
2. Each module checks its model permissions. For a module whose
   `AdminMeta::model_name` is `post`, the conventional permissions are
   `post_add`, `post_change`, `post_delete`, and `post_view`.

`.with_model_permissions(["post"])` contributes these permission names to the
app registration, so Lahak ensures they exist in the `lahak_permissions` table. Assign
the appropriate permissions to admin users or their groups. A regular admin
must have the relevant model permission; a superuser bypasses these per-model
checks. Setting a permission alone does not bypass the site-wide gate or the
admin-user check.

The generated pages and operations require permissions independently:

| Operation | Required permission |
| --- | --- |
| See index | Any model permission |
| Open a list | `{model}_view` |
| Add an item | `{model}_add` |
| Open or submit an edit | `{model}_change` |
| Open or submit delete confirmation | `{model}_delete` |

The admin index only shows modules the current user can access. The list page
also indicates whether the user can add items; edit pages only show the delete
action when the user has delete access.

The built-in user and group modules treat administrator accounts and permission
grants as privileged. Only superusers can grant `is_admin` or `is_superuser`,
change group permissions, manage memberships in groups that grant permissions,
reset an administrator's password, or delete administrator accounts. The last
superuser cannot be deleted. Modules expose this through `AdminForm::authorize`,
`AdminCrudModule::authorize_edit`, and `AdminCrudModule::authorize_delete`;
custom modules that manage privileged objects should override those hooks and
fail closed.

## Audit events

Administrative mutations and authorization failures emit structured tracing
events with the target `lahak::audit`. The fields are:

| Field | Meaning |
| --- | --- |
| `action` | Stable action name such as `admin.create`, `admin.update`, `admin.delete`, `admin.password_change`, or `admin.authorize.*` |
| `model` | Admin model name |
| `target_id` | Item identifier, or `-` for an uncreated item |
| `actor_id` | Authenticated user ID, or `unknown` when the host did not supply one |
| `actor_admin` | Whether the actor has the admin flag |
| `actor_superuser` | Whether the actor is a superuser |
| `outcome` | `success`, `denied`, or `failure` |

Successful events use `info`; denials and failures use `warn`. Passwords,
tokens, and password hashes are never included. Enable them with a tracing
filter such as `RUST_LOG=lahak::audit=info`. Audit records are written through
the host's tracing subscriber; route them to the host's normal log or audit
pipeline.

## Operation history

The built-in auth integration also stores successful admin operations in the
`lahak_admin_log` table and renders them in the admin site:

- The dashboard shows the current user's ten most recent actions under
  “Recent actions” → “My actions”. Add and change entries link to the affected
  object; delete entries are shown without a link.
- Each edit page has a “History” link to `/{model_name}/{item_id}/history`,
  which lists the object's operations with date/time, user, and action. The
  page is paginated at 100 entries and requires view or change permission, plus
  the module's object-level view check (`authorize_view`, which defaults to
  `authorize_edit`).

Only successful add, change, delete, and password-change operations are
recorded. Denied and failed requests remain tracing audit events only. The log
stores the model name, object ID, object display string, action kind, timestamp,
and acting user; it does not store submitted field values or sensitive data.
History survives user deletion, and such entries show “Unknown user”.

The log is implemented through the storage-neutral `AdminHistory` trait in
`lahak_admin::admin::history`. `lahak-auth` provides `DbAdminHistory` and mounts
it automatically. Hosts that assemble `AdminSite` directly without that
extension keep the CRUD flows but do not record or display history. Provide a
custom implementation with `mount_admin_with_history`, or layer your own
`Extension<Arc<dyn AdminHistory>>` when assembling the site yourself.

History entries are capped to the admin site's registered models: if a model is
removed or the current user loses access to it, its entries are hidden from the
dashboard. The table has indexes for recent actions and per-object lookups.
There is currently no automatic retention policy; prune old rows in the host's
operational tooling if the log grows unbounded. Run the `migrate` command after
upgrading so the `lahak_admin_log` table exists.

## Define a module

Core's object-safe `AdminModule` contract exposes metadata and a complete
router.
`AdminCrudModule` in `lahak-admin` provides the typed forms and data operations
used by the standard routes. `AdminMeta` defines the URL segment, singular and
plural labels, the index grouping, and the keys to show in each list row:

```rust,ignore
use lahak_admin::admin::list::AdminListConfig;
use lahak_admin::admin::module::AdminCrudModule;
use lahak::core::admin::AdminMeta;

const POST_META: AdminMeta = AdminMeta::builder("post") // URL segment and permission prefix
    .verbose_name("Post") // translated singular label
    .verbose_name_plural("Posts") // translated plural label
    .group_title("Content") // group heading on the admin index
    .list_columns(&["title", "status"]) // keys returned by get_list
    .build();

const POST_LIST: AdminListConfig = AdminListConfig::new()
    .sortable(&["title"])
    .default_ordering(&["title"])
    .date_hierarchy("created_at")
    .search(&["title", "content"]);

pub struct PostAdmin;

#[async_trait::async_trait]
impl AdminCrudModule for PostAdmin {
    const META: &'static AdminMeta = &POST_META;
    const LIST: AdminListConfig = POST_LIST;
    type AddForm = PostForm;
    type EditForm = PostForm;

    // Implement get_list, get_add_form, get_edit_form, and persistence below.
}
```

The `crud::<PostAdmin>()` adapter supplies the object-safe `AdminModule`
implementation used by the registry, including metadata and routes. Implement
`AdminModule` directly only when a module is not a standard CRUD module.

For each row in the `ListPage` returned by `get_list`, include the item's ID (by
default, a string-valued `id` key) and the keys named by `list_columns`. The
first list column links to the edit page by default. The `AdminMeta::builder`
defaults the ID key to `id` and the linked column to index zero; use
`id_column("slug")` and `link_columns(&[0, 1])` if your row shape needs
different settings. `AdminMeta::builder` is a `const` builder, so metadata can
still be declared in a `const` item. `AdminMeta::new` remains available as a
positional shorthand.

List column headers use the column key with underscores replaced by hyphens as
their Fluent message ID, matching the convention used for form field labels. For
example, `is_active` looks up `is-active` and `username` looks up `username`.
Add the corresponding entries to your app's translation catalog; untranslated
columns fall back to the kebab-case message ID.

The built-in routes are mounted below `/{model_name}/`:

- `GET /` lists items.
- `GET /new` and `POST /new` add an item.
- `GET /{item_id}` and `POST /{item_id}` edit an item.
- `GET /{item_id}/delete` confirms deletion; `POST` performs it.

Every standard admin route has a name. Names are namespaced with `admin:` and
can be used with `reverse()` or the template `urls::url` filter:

| Name | Path |
| --- | --- |
| `admin:index` | `{admin_url}` |
| `admin:{model}_changelist` | `{admin_url}/{model}/` |
| `admin:{model}_add` | `{admin_url}/{model}/new` |
| `admin:{model}_change` | `{admin_url}/{model}/{item_id}` |
| `admin:{model}_delete` | `{admin_url}/{model}/{item_id}/delete` |
| `admin:{model}_history` | `{admin_url}/{model}/{item_id}/history` |

Modules can name their own extra routes by implementing
`AdminCrudModule::named_routes()` or `AdminModule::named_routes()`. The built-in
user module contributes `admin:user_change_password`. See
[Named routes and URL reversing](urls.md).

Admin URLs follow the host's trailing-slash policy. With the default
`application.append_slash = true`, the alternate slash form redirects to the
registered form; for example, `/admin/` redirects to the registered `/admin`
index. See [Trailing slashes](app_registration.md#trailing-slashes).

Implement these methods for the module's data source:

- **`get_list`** (required): Return one page of rows and the total matching
  count as a `ListPage`. The `ListQuery` carries the requested page, ordering,
  filters, date selection and search; the `Request` is available for
  request-specific behavior. Filter and date-option hooks receive request
  `Parts`. See [Admin lists](admin_lists.md) for pagination, count/offset
  handling and the full contract.
- **`get_add_form`**: Return the initial add form, or `None` if unavailable.
- **`get_edit_form`**: Load an item and return its populated edit form, or
  `None` if unavailable. It receives `&TemplateMeta`, so read-only values such
  as timestamps can be formatted with `meta.l10n()` in the request's
  language.
- **`AdminForm::submit`**: Insert when `id` is `None`; otherwise update the
  item identified by `Some(id)`. Return an `AdminSubmitResult` with the display
  name used in the success message and the object ID used by history links.
  `AdminSubmitResult::created`, `updated`, and `without_id` are convenience
  constructors; `without_id` keeps custom modules working when they cannot
  expose an identifier.
- **`delete` / `get_delete_item`**: Delete an item and return its display name,
  or load its name for the confirmation and history pages.

`AdminError` is backend-neutral: use `NotFound`, `BadRequest`, `Internal`, or
`Message` and map your own storage or service errors to them. Lahak supplies the
forms, routes, validation, permission checks, redirects, and CSRF checks; the
app remains responsible for queries, persistence, and schema migrations.

## Admin forms

Both associated form types must implement `AdminForm` and `DeserializeOwned`.
`AdminForm` extends Lahak's `LahakForm` and `CsrfProtected` contracts. A typical
form derives the form, CSRF accessor, deserialization, and validation
implementations, then provides persistence behavior:

```rust,ignore
#[derive(
    Default,
    serde::Deserialize,
    lahak::CsrfProtected,
    lahak::LahakForm,
    validator::Validate,
)]
#[serde(default)]
pub struct PostForm {
    pub authentication_token: String,
    #[validate(length(min = 1))]
    pub title: String,
    #[serde(skip)]
    pub _form_errors: Option<lahak::core::forms::FormErrors>,
}

#[async_trait::async_trait]
impl lahak_admin::admin::module::AdminForm for PostForm {
    async fn submit(
        &self,
        state: &lahak::core::state::AppState,
        id: Option<&str>,
    ) -> Result<
        lahak_admin::admin::module::AdminSubmitResult,
        lahak_admin::admin::errors::AdminError,
    > {
        // Insert when id is None; update the existing item otherwise.
        // Return the object ID and display name for messages and history.
        todo!()
    }
}
```

The derive treats `authentication_token` and `_form_errors` as reserved fields.
See [Reserved fields](forms.md#reserved-fields) for the defaults and how to
rename them.

The standard handlers validate forms, preserve invalid input when redisplaying
it, and use `CsrfProtectedForm` for submissions. Load initial choices in
`get_add_form` and `get_edit_form`; `AdminForm::prepare` can refresh choices or
other data after validation fails. Multiple-choice fields declare their choices
with `#[widget(FilteredSelectMultiple::new(), options = "choices_field")]`
(or `CheckboxSelectMultiple::new()` for compact lists) and a `Choices` field
for the choices; the choices field is skipped automatically.
`AdminForm::prepare` populates dynamic choices before validation. It receives
`&TemplateMeta` and the item ID, so it can also rebuild item-specific values
such as localized read-only displays and links. See
[Widgets](forms/widgets.md#multiple-values-and-choices). See
[Forms](forms.md) for the form lifecycle and [CSRF Protection](csrf.md) for the
token flow.

### Form sections

`AdminCrudModule::fieldsets` groups rendered fields into Django-style sections.
Return an empty slice (the default) to render one untitled section containing
all fields:

```rust,ignore
const POST_FIELDSETS: &[AdminFieldset] = &[
    AdminFieldset::new(None).fields(&["title"]),
    AdminFieldset::new(Some("content")).fields(&["body", "status"]),
    AdminFieldset::new(Some("dates")).fields(&["created_at"]),
];
```

Titles and descriptions are Fluent message IDs. Sections refer to rendered form
field names, not database columns. Fields that are not named by any section are
appended to an untitled section so a stale configuration cannot hide them. Use
the `is_add` argument to return a different layout for the add page.

The admin renders fields in Django-style label/value rows. Titled sections get a
header bar and can be collapsed; untitled sections render without a header. Add
pages and modules without a fieldset configuration use one untitled section, so
every admin form shares the same row layout.

## Change and delete behavior

Modules support change and delete by default. Override `supports_change()` or
`supports_delete()` to return `false` when an operation is not available. If
deletion remains enabled, implement both `delete` (which removes the item and
returns its display name) and, when needed, `get_delete_item` (the name shown on
the confirmation page). The default `delete` implementation returns an error,
so do not leave deletion enabled without implementing it.

## View on site

Implement `AdminCrudModule::view_on_site_url` to add a localized "View on site"
link to an item's edit page. The default returns `None`, so the link is opt-in
and only appears on edit pages, never on add pages:

```rust,ignore
async fn view_on_site_url(
    state: &AppState,
    _meta: &TemplateMeta,
    _id: &str,
    form: Option<&Self::EditForm>,
) -> Result<Option<lahak::core::urls::Url>, AdminError> {
    let Some(form) = form else {
        return Ok(None);
    };
    state
        .urls
        .reverse(
            "blog:post_detail",
            lahak::url_args!("slug" => form.slug.as_str()),
        )
        .map(Some)
        .map_err(AdminError::internal)
}
```

On a normal edit-page render, `form` is the persisted edit form loaded by
`get_edit_form`, so the hook can derive the URL from fields such as a slug,
publish date, or page kind without querying the database again. When a
submitted form is re-rendered after a validation error, only the submitted
values are available, so `form` is `None`; returning `None` hides the link in
that case, while modules that need the link there can look up persisted data
from `state`.

The hook runs after object authorization. Admin routes are not
language-prefixed, so projects with `i18n.language_prefix = "optional"` or
`"required"` can use `meta.reverse_for_language(&meta.language, ...)` when the
link should point to the current admin language's public page; otherwise
reverse the canonical route. The link opts out of htmx boosting so it navigates
to the public page normally.

## Custom actions and routes

Override `get_form_actions` to add links beside the standard edit-form actions.
Override `get_extra_routes` to merge routes beneath the module URL. Custom
handlers should use the module-specific access extractors
(`AdminAddAccess<M>`, `AdminChangeAccess<M>`, or `AdminDeleteAccess<M>`) so
custom actions enforce the same permission rules. For state-changing requests,
use Lahak's CSRF-protected form extractor as well.

## Labels and translations

`verbose_name`, `verbose_name_plural`, and `group_title` are Fluent message IDs,
not necessarily literal display strings. Add them to the admin app's catalog;
lookups use the registered app catalog and then the global catalog. See
[Internationalization](i18n.md#app-specific-catalogs) for catalog setup.

For a working example of the built-in user and group modules, see
`crates/lahak-auth/src/admin/modules.rs` and the integration coverage in
`tests/integration/admin.rs`.

The built-in group form assigns permissions with a checkbox list populated from
the `lahak_permissions` table and sorted by name. Saving a group replaces its
`lahak_groups_permissions` rows with the selected permissions, so clearing the
selection removes all permissions from the group.

The built-in user admin mirrors Django's layout with sections for the account,
personal info, permissions, and important dates. The add page only creates the
account (username, email, and password); flags, groups, and direct permissions
are edited afterwards. The edit page shows the password as a read-only
placeholder linked to the separate change-password form, displays `last_login`
and `created_at` as read-only "Last login" and "Date joined" fields, and labels
`is_admin` as "Staff status". Non-superusers cannot change direct permissions or
membership in groups that grant permissions.
