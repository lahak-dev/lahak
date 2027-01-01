# Lahak

Lahak is a batteries-included web framework for Rust. It borrows Django's
ergonomics and pairs them with explicit SQL, secure defaults, and
server-rendered HTML.

Website: <https://lahak.dev> · Documentation: <https://docs.lahak.dev>

## Status

Lahak is pre-1.0 (currently 0.12.0). APIs may change between minor releases
while the framework stabilizes. PostgreSQL is required.

## Design goals

Lahak takes Django's developer experience as its starting point and rebuilds it
for Rust: keep the parts that make application development pleasant, and drop
the parts that make it slow or opaque.

- **Django ergonomics, Rust foundations.** Configuration, CLI, sessions, auth,
  admin, forms, i18n, email, migrations, and asset handling are designed to
  work together, so a new project starts with a working application instead of
  a pile of integration decisions. There is no interpreter, no garbage
  collector, and no runtime to deploy: just a single binary with predictable
  memory use.
- **Explicit SQL, not an ORM.** Most ORMs trade clarity for convenience: lazy
  loading, implicit N+1 queries, and model classes that slowly absorb business
  logic. Lahak uses `sqlx` and plain SQL. Queries are visible, reviewable, and
  owned by the application; models stay data.
- **Secure by default.** CSRF protection, secure session cookies, production
  security headers, host validation, request body limits, safe redirects, and
  login rate limiting are part of the framework rather than a checklist you
  remember later.
- **Conventions with escape hatches.** `lahak::run!` wires the normal path;
  `run_async`, `build_application`, and the individual crates are there when an
  application needs a custom stack, and the admin can be disabled entirely.
- **HTML first.** Server-rendered Askama templates, htmx in the default
  template, and bundled Pico CSS make interactive pages without a SPA.
  JavaScript is an enhancement, not a requirement.
- **The boring parts ship too.** Migrations, a minifying and gzip-compressing
  asset pipeline, Fluent-based i18n with RTL support and localized formatting,
  pluggable email backends, admin CRUD, project checks, and scaffolding are
  included.

## Features

### Application shell

- A single `lahak::run!` entry point that loads configuration, initializes
  tracing, registers the CLI, and dispatches. `run_with`, `run_async`, and
  `build_application` expose the pieces for custom stacks.
- Layered configuration: built-in defaults, TOML files, and `LAHAK_*`
  environment overrides, with `dump-config` for inspection.
- One Clap CLI shared by the host and its apps; feature crates contribute
  commands such as `create-user` and `migrate`.
- Structured tracing with environment filtering and live reload during
  development.

### HTTP, sessions, and security

- Axum 0.8 routing with app-scoped URL roots, named and unnamed routes, route
  introspection, and trailing-slash redirects.
- PostgreSQL-backed sessions with secure, HTTP-only, SameSite cookies.
- CSRF synchronizer tokens for state-changing forms, including fallback-key
  rotation.
- Production security headers: CSP, HSTS, frame options, permissions policy,
  and more.
- Host validation, request body limits, local-only redirects, and per-user plus
  global login rate limiting.

### Templates and UI

- Askama compile-time templates. `TemplateMeta` provides the language,
  direction, site name, current path, authenticated user, and flash messages.
- Template metadata providers contribute global per-request values.
- htmx in the default template and bundled Pico CSS.
- Session-backed flash messages for user feedback across redirects.

### Forms

- `#[derive(LahakForm)]` generates widgets, field metadata, and presentation
  attributes.
- Validation through `validator`, with field-level and non-field errors.
- A CSRF-protected form extractor and localized error messages.

### Authentication and permissions

- Session-backed authentication with a built-in users table and
  Django-compatible password hashes.
- Pluggable authentication backends.
- Groups plus per-model and custom permissions, with staff and superuser flags.
- Login, logout, and password reset with single-use, hashed, expiring tokens.
- Per-user and global login rate limiting.

### Admin

- A reusable admin site with typed CRUD modules and custom admin pages.
- Paginated lists with opt-in sorting, filters, date hierarchy, and search.
- Operation history and permission-aware access.
- Built-in user and group administration.

### Database

- PostgreSQL via `sqlx`, with explicit SQL instead of an ORM.
- App-owned, dependency-aware migrations, with `migrate` and
  `show-migrations`.
- A `dbshell` command that launches `psql` with the configured connection
  settings and passes extra arguments through to the client.
- Database connectivity and pending-migration checks.

### Internationalization

- Fluent translation catalogs with BCP 47 language negotiation.
- Optional or required language-prefixed URLs for shareable, SEO-friendly
  links.
- Automatic RTL/LTR direction, a language-switching route, and
  app-contributed translations.
- Locale-aware date, time, and number formatting from compiled CLDR data, with
  `meta.l10n()` and `l10n` template filters.

### Email

- Provider-neutral messages with SMTP, file, console, memory, and disabled
  backends.

### Feeds

- RSS 2.0 and Atom 1.0 feed generation from application-supplied items, with
  XML escaping, date formatting, absolute URL resolution, self links, and
  `Last-Modified` responses. No content model or queries are imposed.

### Assets and tooling

- Build-time CSS minification, gzip sidecars, and compile-time embedding.
- ETag/304 caching and `collect-static` for serving assets externally.
- Project checks with stable IDs, tags, deployment thresholds, and
  configurable failure levels.
- Cargo Generate templates for websites and app modules.

## Quick start

Lahak requires Rust 1.94.0 or newer and a PostgreSQL database.

The default configuration connects to `localhost:5432` as `postgres` with no
password and expects a database named `lahak`. Override those values with
`LAHAK_DATABASE__*` environment variables or a TOML configuration file.

To try the bundled demo:

```shell
git clone https://github.com/lahak-dev/lahak
cd lahak
cargo run -p lahak-demo -- migrate
cargo run -p lahak-demo -- run-server
```

To create a new site:

```shell
cargo install cargo-generate
cargo generate --git https://github.com/lahak-dev/lahak \
  --tag v0.12.0 --name my-site scaffolds/site
cd my-site
cargo run -- migrate
cargo run -- run-server
```

The scaffold resolves Lahak from crates.io. See the
[scaffolding guide](https://docs.lahak.dev/scaffolding.html) for the full
workflow and the app-module template.

For a step-by-step tutorial that adds a data-backed app, a validated form, and
admin CRUD, see the
[Getting Started tutorial](https://docs.lahak.dev/getting_started/index.html).

When you are ready to ship, the
[deployment guide](https://docs.lahak.dev/deploying.html) covers the release
build, migrations, systemd, nginx, and a deploy checklist.

## Workspace crates

The reusable pieces are split into workspace crates:

- `lahak` — opinionated entry point: configuration, tracing, CLI dispatch,
  default server assembly, and re-exports of the framework crates and their
  supporting libraries (`askama`, `axum`, `sqlx`, `serde`, `tokio`, and more)
- `lahak-core` — configuration, application registration, built-in CLI
  commands, admin module contract, forms, widgets, and shared HTTP helpers
- `lahak-auth` — authentication, users, permissions, routes, and auth CLI
  commands; built-in user and group admin modules
- `lahak-admin` — the reusable admin site and module framework
- `lahak-assets-build` — build-time CSS minification and asset processing
- `lahak_derive` — procedural macros used by the framework

Applications normally depend on `lahak` and start with a single call:

```rust
fn main() -> Result<(), lahak::Error> {
    lahak::run!(my_app::register_apps)
}
```

`lahak::run!` loads configuration, initializes tracing, registers core, app, and
`run-server` commands, parses the CLI, and dispatches. Applications that need a
custom stack can use `lahak::run_async` or build the router themselves with
`lahak::build_application`; the sub-crates remain public. Feature crates
contribute their own commands through `AppRegistration`; for example,
`lahak-auth` provides `create-user`. All commands are combined in one CLI
registry.

The application enables admin by default. Build it without admin routes with:

```shell
cargo check -p lahak-demo --no-default-features
```

The demo website lives in `apps/demo-site`; the reusable framework components
are workspace crates under `crates/`. To run the demo website with automatic
rebuilds, install [`cargo-watch`](https://crates.io/crates/cargo-watch) and run:

```shell
cargo install cargo-watch
cargo watch -x 'run -p lahak-demo -- run-server'
```

## Scaffolding

The `scaffolds/` directory contains Cargo Generate templates for a standalone
website and app modules. See the
[scaffolding guide](https://docs.lahak.dev/scaffolding.html) for usage and
registration instructions.

## Integration tests

Run the workspace tests, including the demo site's integration suite, with:

```shell
cargo test
```

The integration tests use `LAHAK_SETTINGS` if set, resolving a relative path
from the workspace root when needed. Otherwise they use Lahak's defaults
(`localhost:5432`, user `postgres`, no password). Set
`LAHAK_DATABASE__USERNAME`, `LAHAK_DATABASE__PASSWORD`, or other
`LAHAK_DATABASE__*` variables as needed.
Tests create and drop a temporary database, so the configured database user
must have permission to create and drop databases. The test harness is a
separate workspace package, outside `apps/demo-site`.

## Documentation

The project documentation is an [mdBook](https://rust-lang.github.io/mdBook/)
located in `docs/`. Install `mdbook` with Cargo:

```shell
cargo install mdbook
```

Then build the documentation with:

```shell
cd docs
mdbook build
```

To preview the documentation locally while editing:

```shell
cd docs
mdbook serve
```

The docs share the landing page's design tokens and fonts. Theme overrides
live in `docs/theme/`: `index.hbs` adds the branded header and footer,
`css/lahak.css` holds the palette and component styling, and `fonts/` contains
the self-hosted Inter, Space Grotesk, JetBrains Mono, and Noto Sans Hebrew
faces. The `index.hbs` template tracks mdBook's upstream template, so re-check
it when upgrading mdBook. Rebuild with `mdbook build` after changing any theme
file.

## Contributing

Contributions are welcome. See
[CONTRIBUTING.md](https://github.com/lahak-dev/lahak/blob/main/CONTRIBUTING.md)
for the development workflow and
[SECURITY.md](https://github.com/lahak-dev/lahak/blob/main/SECURITY.md) for
reporting vulnerabilities privately. Release notes are in
[CHANGELOG.md](https://github.com/lahak-dev/lahak/blob/main/CHANGELOG.md).

## License

Licensed under either of

- Apache License, Version 2.0
  ([LICENSE-APACHE](https://github.com/lahak-dev/lahak/blob/main/LICENSE-APACHE))
- MIT license
  ([LICENSE-MIT](https://github.com/lahak-dev/lahak/blob/main/LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

Bundled third-party assets and their notices are listed in
[THIRD-PARTY-NOTICES.md](https://github.com/lahak-dev/lahak/blob/main/THIRD-PARTY-NOTICES.md).

Dependency licenses can be checked with [cargo-deny](https://github.com/EmbarkStudios/cargo-deny):

```shell
cargo install cargo-deny
cargo deny check licenses
```
