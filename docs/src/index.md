# Lahak

Lahak is a batteries-included web framework for Rust. It borrows Django's
ergonomics — configuration, auth, admin, forms, i18n, migrations — and pairs
them with explicit SQL and Rust's runtime characteristics: no interpreter, no
garbage collector, and a single deployable binary.

The project website is <https://lahak.dev>; this book is published at
<https://docs.lahak.dev>.

## Why Lahak

Lahak takes Django's developer experience as its starting point and rebuilds it
for Rust: keep the parts that make application development pleasant, and drop
the parts that make it slow or opaque.

- **Django ergonomics, Rust foundations.** Configuration, CLI, sessions, auth,
  admin, forms, i18n, email, migrations, and asset handling are designed to
  work together, so a new project starts with a working application instead of
  a pile of integration decisions.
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
  asset pipeline, Fluent-based i18n with RTL support, pluggable email backends,
  admin CRUD, project checks, and scaffolding are included.

## What's included

- **Application shell** — a single `lahak::run!` entry point, layered TOML and
  `LAHAK_*` environment configuration, a shared CLI with app-contributed
  commands, tracing, and live reload. See [Configuration](configuration.md) and
  [CLI commands](cli_commands.md).
- **App registration** — apps contribute routes, URL roots, permissions, admin
  modules, migrations, translations, static assets, and CLI commands through one
  explicit registration. See [App registration](app_registration.md).
- **HTTP and security** — Axum 0.8 routing, PostgreSQL-backed sessions, CSRF
  synchronizer tokens, production security headers, host validation, body
  limits, safe redirects, and login rate limiting. See
  [CSRF protection](csrf.md).
- **Templates and UI** — Askama compile-time templates, `TemplateMeta` for
  language, direction, site name, user, and flash messages, template metadata
  providers, htmx in the default template, and bundled Pico CSS.
- **Forms** — derived forms, widgets, `validator` integration, field and
  non-field errors, and a CSRF-protected form extractor. See [Forms](forms.md),
  [Widgets](forms/widgets.md), and [Validation](forms/validation.md).
- **Authentication and permissions** — session-backed auth with a built-in
  users table, Django-compatible password hashes, pluggable backends, groups
  and permissions, staff and superuser flags, password reset, and login rate
  limiting. See [Authentication](auth.md).
- **Admin** — a reusable admin site with typed CRUD modules, custom pages,
  paginated lists with opt-in sorting, filters, date hierarchy, search, and
  operation history. See [Admin](admin.md) and [Admin lists](admin_lists.md).
- **Database** — PostgreSQL via `sqlx`, explicit SQL instead of an ORM, and
  app-owned dependency-aware migrations. See
  [App registration](app_registration.md).
- **Internationalization** — Fluent catalogs, BCP 47 language negotiation,
  RTL/LTR direction, a language-switching route, and app-contributed
  translations. See [Internationalization](i18n.md).
- **Email** — provider-neutral messages with SMTP, file, console, memory, and
  disabled backends. See [Email](email.md).
- **Named and unnamed routes** — Django-style route names, URL reversing, and
  `show-routes` route introspection. See
  [Named routes and URL reversing](urls.md).
- **Tooling** — project checks with stable IDs and deployment thresholds, plus
  Cargo Generate templates for websites and app modules. See
  [Project checks](checks.md) and [Scaffolding](scaffolding.md).

## Status

Lahak is pre-1.0 (currently 0.1.0). APIs may change between minor releases
while the framework stabilizes. PostgreSQL is required.

## Getting started

Lahak requires Rust 1.94.0 or newer and a PostgreSQL database. The default
configuration connects to `localhost:5432` as `postgres` with no password and
expects a database named `lahak`; override those values with
`LAHAK_DATABASE__*` environment variables or a TOML configuration file.

Generate a site with the bundled [Cargo Generate](https://cargo-generate.github.io/cargo-generate/)
template:

```shell
cargo install cargo-generate
cargo generate --git https://github.com/meirkriheli/lahak \
  --path scaffolds/site --name my-site
cd my-site
cargo run -- migrate
cargo run -- run-server
```

The scaffold resolves Lahak from crates.io, so it becomes usable once 0.1.0 is
published; until then, use the demo site in the repository or point the
dependency at a local checkout. See [Scaffolding](scaffolding.md) for the full
workflow, including the app-module template and registration steps.
