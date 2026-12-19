# App Registration

An app contributes its routes and other host integrations through an
`AppRegistration`. The host explicitly registers each app and combines those
contributions when building the server and CLI.

Apps are Rust crates linked into the host application; registration is not a
runtime mechanism for loading arbitrary plugins.

## Define an app

An app exposes a function that returns its registration. Give every app a
stable ID that is unique within the host:

```rust,ignore
use axum::{routing::get, Router};
use lahak::core::{app::AppRegistration, state::AppState};

async fn index() -> &'static str {
    "Hello from the blog app"
}

pub fn register() -> AppRegistration {
    let routes: Router<AppState> = Router::new().route("/", get(index));

    AppRegistration::new("blog", "/blog", routes)
        .with_model_permissions(["post"])
}
```

The constructor arguments are:

- **ID** (`"blog"`): stable app identity and namespace. Keep it unchanged
  between releases, since app-owned resources such as translations and
  migrations may use it for namespacing.
- **URL root** (`"/blog"`): prefix where the app's routes are mounted.
- **Routes**: an Axum `Router<AppState>` containing the app's routes.

An empty URL root merges the app's routes at the top level. Otherwise the host
nests the router below the specified root. For example, the route `"/"` above
is served at `/blog/`.

### Trailing slashes

Routes may be declared with or without a trailing slash. Hosts install Lahak's
trailing-slash middleware so that requests using the other form are redirected
to the registered path. For example, if an app declares `/posts`, then `/posts/`
redirects to `/posts`; if it declares `/posts/`, then `/posts` redirects to
`/posts/`. Exact matches are served directly, query strings are preserved, and
paths that match no route still return `404`.

The behavior is controlled by `application.append_slash`, which defaults to
`true`:

```toml
[application]
append_slash = false
```

or with an environment variable:

```shell
LAHAK_APPLICATION__APPEND_SLASH=false
```

Disabling it restores exact path matching. Static file requests are not
rewritten.

Hosts install the middleware around the complete route tree before merging the
static-file fallback:

```rust,ignore
use axum::middleware;
use lahak::core::http::trailing_slash::{self, TrailingSlash};

let slash_middleware = TrailingSlash::from_routes(
    routes.clone(),
    app_state.clone(),
    settings.application.append_slash,
);

let app = Router::new()
    .merge(routes)
    .with_state(app_state)
    .layer(middleware::from_fn_with_state(
        slash_middleware,
        trailing_slash::redirect,
    ));
```

## Register apps with the host

The host calls each app's `register` function and returns the resulting values
from its `register_apps` function:

```rust,ignore
pub fn register_apps(settings: &Settings) -> Vec<AppRegistration> {
    vec![homepage::register(), auth::register(), blog::register()]
}
```

Pass that function to `lahak::run!`, which validates the complete list, builds
the CLI registry, and dispatches:

```rust,ignore
fn main() -> Result<(), lahak::Error> {
    lahak::run!(my_site::register_apps)
}
```

`validate_registrations` rejects empty IDs, IDs containing characters other
than ASCII letters, digits, hyphens, and underscores, duplicate IDs, and
duplicate app CLI command names. App commands are added to the shared CLI
registry with `lahak::core::app::CliCommandRegistry::register_apps`; core and
host commands are registered with `CliCommandRegistry::register`. The host then
calls `Args::build_cli_with` (or `Args::parse_with`) with the complete registry
and CLI metadata to validate command names, including conflicts between app and
built-in commands.
Custom hosts that build their own registry should validate the registrations
before using them.

## Routes and URL roots

Each app owns its router. Lahak combines registered routers at startup: an
empty root merges the routes directly, while a non-empty root nests them under
that path. Use app-specific roots to keep route ownership clear, for example
`/auth`, `/admin`, and `/blog`.

Registration validation checks app IDs and CLI command names; it does not
resolve overlapping route patterns. Avoid conflicting routes when composing
routers.

## Named and unnamed routes

Apps can optionally name routes so templates and handlers can reverse them
into URLs. Naming is per route: an app may mix named and unnamed routes, and
apps that do not want named routes need no changes.

```rust,ignore
use lahak::core::urls::AppRouter;

let (routes, url_routes) = AppRouter::new()
    .route("post_list", "/posts", get(list))
    .route("post_detail", "/posts/{post_id}", get(detail))
    .route_unnamed("/health", get(health))
    .into_parts();

AppRegistration::new("blog", "/blog", routes)
    .with_url_routes(url_routes)
```

Route names are exposed as `{app-id}:{name}`. Unnamed routes recorded through
`AppRouter` stay unnamed but are included by the `show-routes` command. With a
plain `Router`, add unnamed paths to the manifest with
`RouteManifest::unnamed("/health")`.

See [Named routes and URL reversing](urls.md) for template filters, reversing
from handlers, framework route names, route listing, and handling third-party
routers.

## Permissions

Apps can contribute permission names that Lahak ensures exist in the database:

For admin modules, the conventional model permissions and the extra gate around
the admin app are described in [Admin](admin.md#access-and-permissions).

```rust,ignore
AppRegistration::new("blog", "/blog", routes)
    .with_model_permissions(["post"])
    .with_additional_permissions(["post.publish"])
    .without_permissions(["post_delete"])
```

`with_model_permissions` adds the conventional add, change, delete, and view
permissions for each model name. `with_permissions` sets the permission list;
`with_additional_permissions` appends to it, and `without_permissions` removes
the listed names.

## CLI commands

An app can add Clap subcommands and a handler with `.with_cli(commands,
handler)`. Command names must be globally unique across registered apps and
must not use a built-in Lahak command name. See [CLI Commands](cli_commands.md)
for the handler API and examples.

## Project checks

An app can contribute checks for `lahak check` with `.with_check(check)`:

```rust,ignore
AppRegistration::new("blog", "/blog", routes)
    .with_check(BlogChecks)
```

Checks implement `lahak::core::checks::Check`. See [Project checks](checks.md)
for the trait, tags, severities, and stable message IDs.

## Template metadata providers

An app can contribute typed values to `TemplateMeta` for every rendered page,
not just the routes it owns. Implement `TemplateMetaProvider` and register it
with `.with_template_meta_provider(...)`:

```rust,ignore
use axum::http::request::Parts;
use lahak::core::app::AppRegistration;
use lahak::core::extractors::{TemplateMetaExtensions, TemplateMetaProvider};
use lahak::core::state::AppState;

#[derive(Clone, Debug)]
pub struct SiteBanner {
    pub text: String,
}

pub struct SiteBannerProvider;

#[async_trait::async_trait]
impl TemplateMetaProvider for SiteBannerProvider {
    async fn contribute(
        &self,
        _state: &AppState,
        _parts: &Parts,
        extensions: &mut TemplateMetaExtensions,
    ) {
        extensions.insert(SiteBanner {
            text: "Welcome to the site".to_owned(),
        });
    }
}

pub fn register() -> AppRegistration {
    AppRegistration::new("blog", "/blog", routes)
        .with_template_meta_provider(SiteBannerProvider)
}
```

Providers are global: once registered, they run for every request that
extracts `TemplateMeta`, regardless of which app owns the route. They receive
`&AppState`, so a provider can load database-backed data before inserting it.
The example uses the `async-trait` crate, which your app must depend on when it
implements the async trait directly.

Read the value in a template with the typed accessor:

```html
{% if let Some(banner) = meta.extension::<SiteBanner>() %}
  <p class="site-banner">{{ banner.text }}</p>
{% endif %}
```

The value type must be in scope in the module that defines the Askama template
struct. Providers run in registration order; a later provider can replace a
value inserted earlier for the same type.

Use a provider when the data should appear on every page, such as navigation,
branding, or a notification count. For data that belongs to only one app's
routes, attach normal Axum middleware to that app's router and insert into
`TemplateMetaExtensions` there instead.

See [Internationalization](i18n.md) for the built-in i18n provider.

## App-owned resources

Templates can be compiled in the crate that defines their Askama template
structs.

### Migrations

An app can contribute SQL migrations through `AppRegistration`. Migration IDs
are local to an app; the stable app ID makes the full identity unambiguous:
`blog:0001_create_posts`.

```rust,ignore
use lahak::core::migrations::{AppMigration, MigrationDependency};

const MIGRATIONS: &[AppMigration] = &[
    AppMigration::new(
        "0001_create_posts",
        "Create posts",
        &[],
        include_str!("../migrations/0001_create_posts.up.sql"),
        Some(include_str!("../migrations/0001_create_posts.down.sql")),
    ),
    AppMigration::new(
        "0002_link_authors",
        "Link posts to authors",
        &[MigrationDependency::new("auth", "0001_create_users_table")],
        include_str!("../migrations/0002_link_authors.up.sql"),
        Some(include_str!("../migrations/0002_link_authors.down.sql")),
    ),
];

pub fn register() -> AppRegistration {
    AppRegistration::new("blog", "/blog", routes).with_migrations(MIGRATIONS)
}
```

Each migration declares its direct dependencies. Lahak validates that IDs are
unique, dependencies exist, and the combined graph has no cycles, then applies
migrations in deterministic topological order. SQLx handles transactions,
locking, and checksums; Lahak maps app-scoped IDs to stable SQLx versions and
checks for collisions. `migrate` applies pending migrations, while
`show-migrations` displays app-scoped IDs and status.

This migration registry starts from a fresh database; it does not import the
previous single-migrator SQLx history table.

### Translations

An app can attach its own Fluent loader to its registration:

```rust,ignore
AppRegistration::new("blog", "/blog", routes)
    .with_translations(&*BLOG_LOCALES)
```

The stable app ID selects the catalog for that app's routes. Message IDs remain
local to each catalog; they do not need an app-name prefix. Lookups fall back to
the global core catalog when an app catalog does not define a key. See
[Internationalization](i18n.md#app-specific-catalogs) for catalog layout and
lookup behavior.

### Static assets

Lahak Core provides the shared framework assets (including the base stylesheet
and HTMX) automatically. A host application does not need to define its own
top-level `RustEmbed` type for those files.

Apps with static files embed them with `RustEmbed` and attach the asset type to
their registration. The generated website keeps source assets separate from
the files embedded in the binary:

- Site assets live in `assets-src/` and are processed into
  `$OUT_DIR/site-assets/`.
- Module app assets live in `src/apps/<module>/assets-src/` and are processed
  into `$OUT_DIR/app-assets/<module>/`.

The website scaffold includes a `build.rs` that processes both locations with
`lahak_assets_build::process_assets`. The site embed type points at
`$OUT_DIR/site-assets/` and is registered under the `site` namespace with
`with_static_assets_at::<SiteAssets>("site")`, so its files are served below
`/static/site/`. An app module points its embed type at its generated directory
and registers it normally:

```rust,ignore
#[derive(rust_embed::RustEmbed, Clone)]
#[folder = "$OUT_DIR/app-assets/blog/"]
struct BlogAssets;

pub fn register() -> AppRegistration {
    AppRegistration::new("blog", "/blog", routes)
        .with_static_assets::<BlogAssets>()
}
```

Files are served below `/static/<app-id>/`. CSS is minified as well as gzipped,
so `src/apps/blog/assets-src/css/app.css` is available at
`/static/blog/css/app.min.css`. JavaScript is copied as supplied and gzipped,
and other files are copied unchanged. The server automatically serves the
generated `.gz` sidecar when the client accepts gzip and sets ETags for both
representations. Link the generated `.min.css` names from templates; a
requested `.css` file is not renamed at runtime.

An app with no static files omits `assets-src/`, the embed type, and the
`with_static_assets` call. If an app is a separate Cargo package rather than a
module in the site crate, give that package its own `build.rs` and process its
sources into `$OUT_DIR`:

```rust,ignore
fn main() {
    println!("cargo:rerun-if-changed=assets-src");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo");
    lahak_assets_build::process_assets("assets-src", format!("{out_dir}/assets"));
}
```

Do not process generated files back into the source tree. To export all
registered assets for a front-end server, see
[Collecting Static Assets](cli_commands.md#collecting-static-assets).
