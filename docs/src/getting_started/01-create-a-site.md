# Create a site

## Install the prerequisites

Install Cargo Generate 0.26 or newer once:

```shell
cargo install cargo-generate
```

You also need a PostgreSQL server. Lahak uses the `postgres` user, no password,
and a database named `lahak` by default. Create that database before the first
migration:

```shell
createdb -U postgres lahak
```

If your PostgreSQL setup uses different credentials, leave the database
untouched and set the matching environment variables instead:

```shell
export LAHAK_DATABASE__USERNAME=my-user
export LAHAK_DATABASE__PASSWORD=my-password
export LAHAK_DATABASE__DATABASE_NAME=my_database
```

See [Configuration](../configuration.md) for the full list of settings.

## Generate the site

Create a new site from the bundled template:

```shell
cargo generate --git https://github.com/lahak-dev/lahak \
  --tag v0.12.0 --name my-site scaffolds/site
cd my-site
```

Cargo Generate prompts for the Lahak crate version and a project license, then
creates the site in `my-site/`.

The generated project has a working homepage, authentication, and the admin
site. Its `src/main.rs` is small because `lahak::run!` loads configuration,
initializes tracing, registers the built-in commands, and dispatches:

```rust,ignore
use my_site::apps::register_apps;

fn main() -> Result<(), lahak::Error> {
    lahak::run!(register_apps)
}
```

Application code lives under `src/apps/`. The homepage app is a useful
reference for routes and templates:

```text
assets-src/
  css/
    site.css          site stylesheet source
src/
  apps/
    homepage/
      mod.rs          app registration, asset type, and routes
      routes.rs       handlers and template structs
      templates/
        index.html    Askama template
  apps/mod.rs         registers every app
  lib.rs
  main.rs
templates/
  base.html           shared layout
build.rs              minifies and gzips embedded assets
askama.toml           template search paths
```

The build script processes site assets from `assets-src/` and module app assets
from `src/apps/*/assets-src/` into Cargo's `OUT_DIR`. The resulting CSS is
minified and both CSS and JavaScript are gzip-compressed. Templates link the
generated files under `/static/site/`; for site styles that is
`/static/site/css/site.min.css`. Edit `assets-src/css/site.css`, not the
generated output.

## Apply migrations and run

The auth app ships migrations for its users, groups, permissions, admin log, and
password reset tokens. Apply them:

```shell
cargo run -- migrate
```

Then start the server:

```shell
cargo run -- run-server
```

Open <http://127.0.0.1:8000>. You should see the generated homepage.

Press <kbd>Ctrl</kbd>+<kbd>C</kbd> to stop the server.

## Make your first change

Open `src/apps/homepage/templates/index.html` and replace the body with:

```html
{% extends "base.html" %}

{% block title %}Home{% endblock %}

{% block content %}
  <h1>My Lahak site</h1>
  <p>This page is rendered from an Askama template.</p>
{% endblock %}
```

Stop the server and start it again:

```shell
cargo run -- run-server
```

Refresh the browser. Askama compiles templates into the binary at build time, so
changes to templates require a rebuild. During development you can use
[`cargo-watch`](https://crates.io/crates/cargo-watch) to rebuild automatically:

```shell
cargo install cargo-watch
cargo watch -x 'run -- run-server'
```

Next: [add an app](02-add-an-app.md) for the notes feature.
