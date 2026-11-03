# Admin

`lahak-admin` provides a reusable admin site: an index of registered modules,
list pages, and the standard add, edit, and delete-confirmation flows. It does
not infer database models or perform persistence automatically. Each app
defines its modules, forms, queries, and writes, then mounts the resulting
`AdminApp` like any other Lahak app.

## Register an admin app

Build an `AdminSite`, register each module, and expose its routes through an
`AppRegistration`:

```rust,ignore
use axum_login::predicate_required;
use lahak_admin::{AdminApp, AdminSite};
use lahak_core::app::AppRegistration;

pub fn register(settings: &lahak_core::configuration::Settings) -> AppRegistration {
    let site = AdminSite::new()
        .register::<PostAdmin>()
        .register::<CategoryAdmin>();
    let routes = AdminApp::new(site).routes().layer(predicate_required!(
        lahak_admin::admin::access::can_connect_to_admin,
        lahak_auth::routes::create_redirect_for_login()
    ));

    AppRegistration::new("blog-admin", settings.application.admin_url.clone(), routes)
        .with_model_permissions(["post", "category"])
        .with_static_assets::<lahak_admin::StaticAssets>()
        .with_translations(&*lahak_admin::LOCALES)
}
```

The route predicate is the outer, site-wide gate used by Lahak's auth admin
app: anonymous users are redirected to login, and only users marked as admins
or superusers can enter. If an app uses a different authentication setup, apply
its equivalent gate. `AppRegistration` mounts the routes at
`settings.application.admin_url`; see [App Registration](app_registration.md)
for how the host combines registrations. The static assets and translations
are optional if the host supplies alternatives.

## Access and permissions

Admin access has two levels:

1. The site-wide route gate decides who may enter the admin area. The provided
   `can_connect_to_admin` predicate accepts users with `is_admin` or
   `is_superuser` set.
2. Each module checks its model permissions. For a module whose
   `AdminMeta::model_name` is `post`, the conventional permissions are
   `post_add`, `post_change`, `post_delete`, and `post_view`.

`.with_model_permissions(["post"])` contributes these permission names to the
app registration, so Lahak ensures they exist in the permissions table. Assign
the appropriate permissions to admin users or their groups. A regular admin
must have the relevant model permission; a superuser bypasses these per-model
checks. Setting a permission alone does not bypass the site-wide gate or the
admin-user check.

The generated pages and operations require permissions independently:

| Operation | Required permission |
| --- | --- |
| See the module in the admin index / open its list | Any of the model permissions |
| Add an item | `{model}_add` |
| Open or submit an edit | `{model}_change` |
| Open or submit delete confirmation | `{model}_delete` |

The admin index only shows modules the current user can access. The list page
also indicates whether the user can add items; edit pages only show the delete
action when the user has delete access.

## Define a module

An `AdminModule` connects a module's metadata, forms, and data operations to the
standard routes. `AdminMeta` defines the URL segment, singular and plural
labels, the index grouping, and the keys to show in each list row:

```rust,ignore
use lahak_admin::admin::module::{AdminMeta, AdminModule};

const POST_META: AdminMeta = AdminMeta::new(
    "post",       // URL segment and permission prefix
    "Post",       // translated singular label
    "Posts",      // translated plural label
    "Content",    // group heading on the admin index
    &["title", "status"], // keys returned by get_list
);

pub struct PostAdmin;

#[async_trait::async_trait]
impl AdminModule for PostAdmin {
    const META: &'static AdminMeta = &POST_META;
    type AddForm = PostForm;
    type EditForm = PostForm;

    // Implement get_list, get_add_form, get_edit_form, and persistence below.
}
```

For each row returned by `get_list`, include the item's ID (by default, a
string-valued `id` key) and the keys named by `list_columns`. The first list
column links to the edit page by default. `AdminMeta::new` defaults the ID key
to `id` and the linked column to index zero; use `id_column_name` and
`link_column_indexes` if your row shape needs different settings.

The built-in routes are mounted below `/{model_name}/`:

- `GET /` lists items.
- `GET /new` and `POST /new` add an item.
- `GET /{item_id}` and `POST /{item_id}` edit an item.
- `GET /{item_id}/delete` confirms deletion; `POST` performs it.

Implement these methods for the module's data source:

| Method | Purpose |
| --- | --- |
| `get_list` | Required. Return `Vec<serde_json::Value>` rows for the list; the `Request` is available for filtering or other request-specific behavior. |
| `get_add_form` | Return the initial add form, or `None` to show that no form is available. |
| `get_edit_form` | Load an item and return its populated edit form, or `None` if it has no form. |
| `AdminForm::submit` | Insert when `id` is `None`; update the item identified by `Some(id)` otherwise. Return a display name for the success message. |
| `delete` / `get_delete_item` | Delete the item and return its display name / load the name for the confirmation page. |

`AdminError` converts SQLx and JSON errors into HTTP responses. Lahak supplies
the forms, routes, validation, permission checks, redirects, and CSRF checks;
the app remains responsible for queries, persistence, and schema migrations.

## Admin forms

Both associated form types must implement `AdminForm` and `DeserializeOwned`.
`AdminForm` extends Lahak's `LahakForm` and `CsrfProtected` contracts. A typical
form derives the form, deserialization, and validation implementations, then
provides the CSRF token and persistence behavior:

```rust,ignore
#[derive(Default, serde::Deserialize, lahak_derive::LahakForm, validator::Validate)]
#[serde(default)]
pub struct PostForm {
    #[widget(input_type = "hidden")]
    pub authentication_token: String,
    #[validate(length(min = 1))]
    pub title: String,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<lahak_core::forms::FormErrors>,
}

impl lahak_core::forms::CsrfProtected for PostForm {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
}

#[async_trait::async_trait]
impl lahak_admin::admin::module::AdminForm for PostForm {
    async fn submit(
        &self,
        state: &lahak_core::state::AppState,
        id: Option<&str>,
    ) -> Result<String, lahak_admin::admin::errors::AdminError> {
        // Insert when id is None; update the existing item otherwise.
        // Return a display name for the success message.
        todo!()
    }
}
```

The standard handlers validate forms, preserve invalid input when redisplaying
it, and use `CsrfProtectedForm` for submissions. Load initial choices in
`get_add_form` and `get_edit_form`; `AdminForm::prepare` can refresh choices or
other data after validation fails. See [Forms](forms.md) for widgets and
validation details, and
[CSRF Protection](csrf.md) for the token flow.

## Change and delete behavior

Modules support change and delete by default. Override `supports_change()` or
`supports_delete()` to return `false` when an operation is not available. If
deletion remains enabled, implement both `delete` (which removes the item and
returns its display name) and, when needed, `get_delete_item` (the name shown on
the confirmation page). The default `delete` implementation returns an error,
so do not leave deletion enabled without implementing it.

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
`crates/lahak-auth-admin/src/admin.rs` and the integration coverage in
`tests/integration/admin.rs`.
