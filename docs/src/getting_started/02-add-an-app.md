# Add an app

Lahak applications are composed from app modules. Each app owns a router, an
optional URL prefix, and any migrations, permissions, admin modules, or
translations it contributes.

## Generate the notes app

From the site root, generate a new module with the app template:

```shell
cargo generate --git https://github.com/meirkriheli/lahak \
  --path scaffolds/app --name notes --init --no-workspace
```

This creates `src/apps/notes/` with a registration, a handler, and a template.
The generated `src/apps/notes/mod.rs` looks like this:

```rust,ignore
//! The notes application module.

mod routes;

use crate::core::app::AppRegistration;
use axum::{routing::get, Router};

/// Register the notes app and its routes.
pub fn register() -> AppRegistration {
    AppRegistration::new(
        "notes",
        "/notes",
        Router::new().route("/", get(routes::index)),
    )
}
```

`AppRegistration::new` takes three values:

- **ID** (`"notes"`): a stable name, used for namespacing routes, migrations,
  translations, and permissions.
- **URL root** (`"/notes"`): the prefix where the app's routes are mounted.
- **Routes**: an Axum `Router` owned by the app.

The route `"/"` above becomes the app's index at `/notes`.

The generated handler and template are deliberately minimal:

```rust,ignore
use askama::Template;
use lahak::TemplateResponse;

use crate::core::extractors::TemplateMeta;
use crate::core::i18n;
use crate::core::i18n_args;
use crate::core::urls;

/// The notes index template.
#[derive(Template, TemplateResponse)]
#[template(path = "notes/templates/index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

/// Render the notes index page.
pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
```

```html
{% extends "base.html" %}

{% block title %}Notes{% endblock %}

{% block content %}
  <h1>Notes</h1>
  <p>The notes app is mounted at <code>/notes</code>.</p>
{% endblock %}
```

The `i18n` and `urls` imports are used by the shared `base.html` template,
which renders the language selector and authentication links. Keep them even if
the notes template itself does not call those helpers yet.

## Register the app

Add `notes::register()` to the site's app list in `src/apps/mod.rs`:

```rust,ignore
//! Application registrations for this site.

pub mod homepage;
pub mod notes;

use crate::core::app::AppRegistration;
use crate::core::configuration::Settings;

/// Register the site's apps and validate their registrations.
pub fn register_apps(_settings: &Settings) -> Vec<AppRegistration> {
    let registrations = vec![
        homepage::register(),
        notes::register(),
        crate::auth::register(),
    ];
    crate::core::app::validate_registrations(&registrations).expect("invalid app registrations");
    registrations
}
```

`crate::auth::register()` is the built-in authentication app. The site's admin
is wired in by `lahak::run!` when the default `admin` feature is enabled.

## Run it

Start the server again and open <http://127.0.0.1:8000/notes>:

```shell
cargo run -- run-server
```

The app's index route resolves to `/notes`. Lahak's trailing-slash middleware
redirects the other form automatically: with the default
`application.append_slash = true`, `/notes/` redirects to `/notes`.

You can inspect the registered route table without starting the server:

```shell
cargo run -- show-routes
```

Next: [store the notes in PostgreSQL](03-database.md).
