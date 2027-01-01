# Scaffolding

Lahak provides two templates under `scaffolds/`, using
[Cargo Generate](https://cargo-generate.github.io/cargo-generate/): one for a
website and one for an app module.
Install Cargo Generate 0.26 or newer if needed:

```shell
cargo install cargo-generate
```

For a guided walkthrough that starts from these templates and builds a
data-backed app with a form and admin CRUD, see the
[Getting Started tutorial](getting_started/index.md).

## Create a website

Generate a standalone website from the Lahak repository:

```shell
cargo generate --path /path/to/lahak/scaffolds/site --name my-site
```

The template uses Lahak dependencies by crates.io version, not local paths. Set
the Lahak crate version when prompted; it defaults to `0.11.0`.

The generated site requires Rust 1.94.0 or newer. It depends on `lahak` at
runtime and uses Lahak's re-exported crates; only `lahak-assets-build` is listed
separately as a build dependency. Its `Cargo.toml` also includes tuned debug and
release profiles: debug builds keep line tables only and omit dependency debug
info for faster builds and links, while release builds use ThinLTO with one
codegen unit for better runtime performance.

The generated site includes a homepage, authentication, and the admin site by
default. Site-specific styles live in `assets-src/`; its `build.rs` minifies and
gzips them into `$OUT_DIR/site-assets/`, which is embedded at compile time and
served under `/static/site/`. Add CSS or JavaScript under `assets-src/` and
link the generated `.min.css` names from templates.

Its `main.rs` delegates to `lahak::run!`, which loads configuration,
initializes tracing, registers the core, app, and `run-server` commands, and
dispatches. Start it after configuring PostgreSQL:

```shell
cargo run -- migrate
cargo run -- run-server
```

## Create an app module

From the generated website's root, run:

```shell
cargo generate \
  --path /path/to/lahak/scaffolds/app \
  --name blog \
  --init
```

This creates `src/apps/blog/`, including its own `templates/` and
`assets-src/` directories. The site's `build.rs` discovers
`src/apps/*/assets-src/`, minifies and gzips those files into
`$OUT_DIR/app-assets/<module>/`, and the generated app embeds and links its
starter stylesheet. The app is a module in the website crate, not a separate
Cargo package. Register it in `src/apps/mod.rs`:

```rust,ignore
pub mod blog;

use crate::core::app::AppRegistration;
use crate::core::configuration::Settings;

pub fn register_apps(_settings: &Settings) -> Vec<AppRegistration> {
    let registrations = vec![
        homepage::register(),
        blog::register(),
        crate::auth::register(),
    ];
    crate::core::app::validate_registrations(&registrations)
        .expect("invalid app registrations");
    registrations
}
```

The generated app uses `/blog` as its URL root. Change the app ID and URL root
in `src/apps/blog/mod.rs` if needed. See [App Registration](app_registration.md)
for how apps contribute routes, CLI commands, migrations, and translations.
