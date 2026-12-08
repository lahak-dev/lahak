# Named routes and URL reversing

Lahak can build URLs from route names, similar to Django's `reverse()` and
`{% url %}` tag.

Axum has no named routes and does not expose its route table, so Lahak keeps a
small, optional name-to-pattern manifest alongside the router. Request
dispatch is still performed entirely by Axum; the manifest is only consulted
when generating a URL.

## Names

Route names are namespaced by the app's stable ID:

```text
blog:post_detail
auth:login
admin:user_change
i18n:set_language
```

Framework-owned routes use the reserved `admin:` and `i18n:` namespaces. App
IDs `admin` and `i18n` are therefore reserved. Route names may contain ASCII
letters, digits, `-`, `_`, and `.`; the namespace separator is added by Lahak.

## Declaring named routes

Use `AppRouter` when every route in the app can be declared through it:

```rust,ignore
use lahak::core::urls::AppRouter;

pub fn register() -> AppRegistration {
    let (routes, url_routes) = AppRouter::new()
        .route("post_list", "/posts", get(list))
        .route("post_detail", "/posts/{post_id}", get(detail))
        .into_parts();

    AppRegistration::new("blog", "/blog", routes)
        .with_url_routes(url_routes)
}
```

Or keep a plain Axum `Router` and attach a manifest:

```rust,ignore
use lahak::core::urls::{RouteManifest, NamedRoute};

let routes = Router::new()
    .route("/posts", get(list))
    .route("/posts/{post_id}", get(detail));

let url_routes = RouteManifest::new()
    .route("post_list", "/posts")
    .route("post_detail", "/posts/{post_id}");

AppRegistration::new("blog", "/blog", routes)
    .with_url_routes(url_routes)
```

The path is the same Axum path, including `{param}` and `{*rest}` syntax.

### Mixing named and unnamed routes

Naming is per route, not per app. A plain `Router` remains fully supported:

```rust,ignore
use lahak::core::urls::{NamedRouteExt, RouteManifest};

let mut url_routes = RouteManifest::new().unnamed("/health");

let routes = Router::new()
    .route("/health", get(health))                                   // unnamed
    .named_route(&mut url_routes, "post_list", "/posts", get(list))   // named
    .named_route(&mut url_routes, "post_detail", "/posts/{post_id}", get(detail))
    .layer(tower_http::trace::TraceLayer::new_for_http());            // normal Axum

AppRegistration::new("blog", "/blog", routes)
    .with_url_routes(url_routes);
```

Unnamed routes dispatch normally; they simply cannot be reversed. Add their
paths to the manifest with `.unnamed(...)` so commands such as `show-routes` can
list them.

`AppRouter` supports the same mix with `route_unnamed` and `merge_unnamed`,
which is useful when an app combines its own routes with a third-party
router:

```rust,ignore
let (routes, url_routes) = AppRouter::new()
    .route("post_list", "/posts", get(list))
    .route_unnamed("/health", get(health))
    .merge_unnamed(vendor::routes())
    .into_parts();
```

`route_unnamed` records the path automatically. Paths merged from an opaque
router with `merge_unnamed` are not visible to Lahak; add them to the manifest
explicitly if they need to appear in `show-routes`.

## Reversing in Rust

`AppState` carries the registry:

```rust,ignore
use lahak::url_args;

let url = state
    .urls
    .reverse("blog:post_detail", url_args!("post_id" => post.id))?;
```

With query parameters:

```rust,ignore
let url = state.urls.reverse_with_query(
    "blog:post_list",
    url_args!(),
    url_args!("page" => 2, "q" => "rust"),
)?;
```

Path parameters are percent-encoded. A `{*rest}` wildcard keeps `/`
separators and encodes each segment individually.

Errors are explicit: an unknown name, a missing parameter, or an extra
parameter returns `ReverseError`.

## Reversing in templates

Import the `urls` module in the Rust module that defines the Askama template:

```rust,ignore
use lahak::core::urls;
```

Then:

```html
<a href="{{ "blog:post_list" | urls::url }}">All posts</a>
<a href="{{ "blog:post_detail" | urls::url(urls::args!("post_id" => post.id)) }}">
  {{ post.title }}
</a>
```

For query strings, append encoded values as usual:

```html
<a href="{{ "auth:login" | urls::url }}?next={{ meta.path|urlencode_strict }}">
  Login
</a>
```

A missing route or argument fails template rendering, rather than emitting a
broken link.

## Localized URLs

When [`i18n.language_prefix`](i18n.md#language-prefixes-in-urls) is `optional`
or `required`, the `url` template filter and the `TemplateMeta` reverse helpers
automatically prepend the current request's language prefix to app routes:

```html
<a href="{{ "blog:post_list" | urls::url }}">All posts</a>
```

On `/he/`, the link above becomes `/he/blog/posts/`. Framework-owned `admin:`
and `i18n:` routes are never prefixed, so admin and language-switching links
keep working from localized pages.

In Rust handlers, prefer the `TemplateMeta` helpers over reversing directly
from `AppState`:

```rust,ignore
let url = meta.reverse_with_query(
    "auth:login",
    url_args!(),
    url_args!("next" => meta.path.clone()),
)?;
```

`state.urls.reverse(...)` remains available for framework-owned routes and for
code that does not have a request language. `meta.localized_path("/")` prefixes
a local path with the request's language when appropriate.

### Linking to another language

Use `urls::url_for` to build a named-route link in an explicit language:

```html
<a href="{{ "blog:post_list" | urls::url_for("he") }}">עברית</a>
<a href="{{ "blog:post_detail" | urls::url_for("he", urls::args!("post_id" => post.id)) }}">
  {{ post.title }}
</a>
```

The language value is a configured BCP 47 identifier or alias. In `optional`
mode the default language resolves to its unprefixed canonical URL; other
languages get their prefix. In `required` mode every language gets its prefix.
Framework-owned `admin:` and `i18n:` routes remain unprefixed.

Explicit-language links fail when `i18n.language_prefix = "none"`, because the
language cannot be represented in the URL. They also fail for unknown
languages. A failed reverse fails template rendering rather than emitting an
ambiguous link.

In Rust handlers, use the matching helpers:

```rust,ignore
let url = meta.reverse_for_language("he", "blog:post_list", url_args!())?;
let url = meta.reverse_with_query_for_language(
    "he",
    "blog:post_list",
    url_args!(),
    url_args!("page" => 2),
)?;
```

Route manifests describe the unprefixed app path. The language branch is added
when the router is assembled, so `show-routes` lists the underlying app route
patterns rather than one entry per language.

## Listing routes

Use the `show-routes` CLI command to inspect the routes Lahak recorded:

```bash
cargo run -p lahak-demo -- show-routes
```

It prints named and unnamed routes, with `-` in the name column for unnamed
ones. Only paths present in the route manifests are listed; see
[Mixing named and unnamed routes](#mixing-named-and-unnamed-routes) for how to
record them.

## Framework routes

The built-in auth, i18n, and admin routes are named automatically.

| Name | Path |
| --- | --- |
| `auth:login` | `/auth/login` |
| `auth:logout` | `/auth/logout` |
| `i18n:set_language` | `/i18n/language` |
| `admin:index` | `{admin_url}` |
| `admin:{model}_changelist` | `{admin_url}/{model}/` |
| `admin:{model}_add` | `{admin_url}/{model}/new` |
| `admin:{model}_change` | `{admin_url}/{model}/{item_id}` |
| `admin:{model}_delete` | `{admin_url}/{model}/{item_id}/delete` |
| `admin:{model}_history` | `{admin_url}/{model}/{item_id}/history` |
| `admin:{model}_change_password` | `{admin_url}/{model}/{item_id}/change-password` |

Admin modules can name additional routes by implementing
`AdminCrudModule::named_routes()` or `AdminModule::named_routes()`. Paths are
relative to the module URL and are exposed as `admin:{model}_{name}`.

## Opaque routers and third-party packages

A route whose path pattern is not known cannot be reversed. This affects
third-party Axum packages and nested routers that do not expose route names.
Lahak supports three approaches:

1. **Name the mount point.** `RouteManifest::mount("vendor", "/vendor")` adds
   `vendor` for the root and `vendor_path` for `/vendor/{*path}`.
2. **Name the public paths yourself.** Add the patterns the host needs to a
   `RouteManifest`.
3. **Let the package expose its own manifest.** Merge it with the app's
   manifest.

```rust,ignore
let manifest = RouteManifest::new().mount("vendor", "/vendor");
// vendor      -> /vendor
// vendor_path -> /vendor/{*path}
```

Nothing forces a package to adopt Lahak. Routes that are not named are still
mounted and dispatched normally; `reverse()` simply reports an unknown route.

## Validation

`validate_registrations` rejects:

- duplicate route names within an app;
- names containing characters outside the allowed set;
- paths that are not absolute or do not use valid Axum syntax;
- app IDs in the reserved `admin` or `i18n` namespaces.

The registry is built once at startup. Because framework route names are
generated from the same admin module metadata that mounts the routes, the
built-in names are always present.
