# Changelog

All notable changes to Lahak are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Lahak is pre-1.0, so minor releases may contain breaking API changes.

## [Unreleased]

## [0.12.0] - 2027-01-02

### Added

- `lahak-core::l10n` (re-exported as `lahak::l10n`, with `L10nFormatter` and
  `Style` in the prelude): locale-aware date, time, and number formatting from
  CLDR data compiled into the binary through ICU4X, following the request's
  negotiated language and `meta.direction`. `TemplateMeta::l10n()` exposes the
  formatter, and the `l10n::date`, `l10n::datetime`, `l10n::time`, and
  `l10n::number` Askama filters format template values. Dates are Gregorian and
  formatted in the offset they carry; RTL dates are bidi-isolated. Admin
  history, user edit timestamps, and list counts now use the formatter. See
  [Localization](docs/src/l10n.md).

### Changed

- Admin list counts (`result-count`, `total-count`, `history-entry-count`)
  receive a pre-formatted `$formatted` Fluent argument alongside the raw
  `$count` used for plural selection.
- `AdminCrudModule::get_edit_form` and `AdminForm::prepare` now receive
  `&TemplateMeta` so they can format item-specific values in the request's
  language.

## [0.11.0] - 2027-01-01

### Added

- `lahak::http::cache` (`lahak-core::http::cache`, and `CacheControl`, `ETag`,
  `LastModified`, and `Validators` in the prelude): HTTP caching validators and
  `Cache-Control` helpers. `cacheable` and `not_modified` answer conditional
  requests with `304 Not Modified` following RFC 9110 precedence
  (`If-None-Match` before `If-Modified-Since`, weak tag comparison, tag lists,
  and `*`). See [HTTP caching](docs/src/http_caching.md).
- `Feed::respond(format, &HeaderMap)` renders a feed and answers matching
  conditional requests with `304`.

### Changed

- Feed responses now include a quoted `ETag` derived from the rendered body.
  `Feed::response` keeps its signature and delegates to `Feed::respond`.
- Static assets now emit a correctly quoted `ETag` and honor both
  `If-None-Match` and `If-Modified-Since` through the shared cache helpers.
  `Vary: Accept-Encoding` remains on both `200` and `304` responses.

## [0.10.0] - 2027-01-01

### Added

- `lahak-core::feed` (re-exported as `lahak::feed`, and `Feed`, `FeedFormat`,
  `FeedItem`, `Author`, and `Enclosure` in the prelude): RSS 2.0 and Atom 1.0
  feed rendering from application-supplied items. The module handles XML
  escaping, RFC 2822/RFC 3339 dates, relative URL resolution against a base
  URL, self links, GUID defaults, enclosures, authors, XML stylesheets,
  content types, and `Last-Modified` response headers. It has no database
  model, feature flag, or contrib-app registration; applications supply their
  own queries and routes. See [Feeds](docs/src/feed.md).

## [0.9.0] - 2026-12-22

### Changed

- Move the admin edit page's History and "View on site" links from the form
  action row into the page heading, opposite the title.

## [0.8.0] - 2026-12-22

### Added

- Re-export supporting crates from `lahak`: `async_trait`, `axum_csrf`,
  `clap`, `fluent_templates`, `rust_embed`, `serde`, `serde_json`, `sqlx`,
  `time`, `tokio`, `tower_http`, `tower_livereload`, `tower_sessions`,
  `tower_sessions_core`, `tower_sessions_sqlx_store`, `tracing`, and
  `validator` alongside `askama` and `axum`. Applications can use these through
  `lahak` instead of duplicating matching dependencies in `Cargo.toml`.

### Changed

- `TemplateResponse` and `LahakForm` derives now resolve `axum` and `validator`
  through `lahak-core`, so applications that depend only on `lahak` can use
  them without direct dependencies.
- The site scaffold and demo site now depend only on `lahak` (the scaffold
  still uses `lahak-assets-build` in its build script).
- Tune development and release build profiles: debug builds retain line tables
  only and omit dependency debug info for faster compiles and links, while
  release builds use ThinLTO with a single codegen unit for better runtime
  performance. The site scaffold includes the same profiles.

## [0.7.0] - 2026-12-22

### Changed

- Pass the loaded edit form to `AdminCrudModule::view_on_site_url` as
  `Option<&Self::EditForm>` so modules can build the public URL from existing
  form data instead of querying the item again. The argument is `None` when
  re-rendering after a validation error, since only the submitted form is
  available then.

## [0.6.0] - 2026-12-22

### Added

- Add an optional `AdminCrudModule::view_on_site_url` hook that shows a
  localized "View on site" link on admin edit pages when the module has a
  public page for the item.

## [0.5.0] - 2026-12-21

### Added

- Add `FilteredSelectMultiple`, a Django `filter_horizontal`-style searchable
  two-pane multiple-select widget with bundled CSS and JavaScript and a no-JS
  fallback. It is localized, RTL-aware, and re-initializes after htmx swaps.
- Use `FilteredSelectMultiple` for the built-in admin user group/permission and
  group permission fields.
- Add Django-style **Save and continue editing** and **Save and add another**
  actions to admin model add/edit forms, with permission-aware visibility and
  redirects that preserve the `next` target.

### Changed

- Update `axum_csrf` to 0.12.0.

### Fixed

- Initialize `FilteredSelectMultiple` from the server-rendered `selected`
  attributes instead of live option state so browser form-state restoration
  after same-URL navigation (such as save and continue editing) does not clear
  or desynchronize selected options.

## [0.4.0] - 2026-12-20

### Changed

- Include a build script and asset pipeline in the site scaffold. Site assets
  in `assets-src/` and module app assets in `src/apps/*/assets-src/` are
  minified and gzipped into `OUT_DIR` and embedded automatically. The app
  scaffold now includes a starter stylesheet, embedding type, and registration.

## [0.3.1] - 2026-12-19

### Fixed

- Accept `--config` / `-c` after a subcommand, and stop scanning for the config
  option after `--` so `dbshell -- -c ...` forwards `-c` to `psql` instead of
  treating it as the configuration path.

## [0.3.0] - 2026-12-19

### Added

- Add a `dbshell` command that launches `psql` with the configured database
  connection settings. Passwords are supplied through `PGPASSWORD`, TLS settings
  map to `PGSSLMODE`, and arguments after `--` are forwarded to `psql`.
- Add a `const` builder for `AdminMeta` so admin module metadata can be declared
  in constants. `AdminMeta::new` remains available as a positional shorthand.
- Send `X-Robots-Tag: noindex, nofollow` on admin responses by default so
  search engines do not index the admin area. The middleware and header helper
  are exported for hosts that mount the admin router themselves.

## [0.2.0] - 2026-12-15

### Added

- Add a light/dark theme toggle to the generated site, demo site, auth pages,
  and admin site. Pages follow the operating system color scheme by default and
  remember an explicit choice in `localStorage`.
- Add bundled htmx to the admin site. Admin navigation and forms are boosted,
  and list sorting, filtering, search, and pagination update the list in place
  while keeping working no-JavaScript links. Targeted htmx requests receive
  partial list, history, and form responses; ordinary requests continue to
  receive full pages, redirects, and validation errors without JavaScript.

### Changed

- Isolate the admin site's assets: admin pages now load their own Pico CSS,
  base stylesheet, admin stylesheet, and htmx from `/static/admin/` instead of
  sharing site assets from `/css/`, `/js/`, or `/static/auth/`.
- Admin list and history URLs are now root-relative rather than query-only,
  so htmx requests and browser history updates resolve against the admin page
  path.

### Fixed

- Update `lettre` to 0.11.26 to pick up fixes for RUSTSEC-2026-0665 through
  RUSTSEC-2026-0669.

## [0.1.1] - 2026-12-08

### Fixed

- Generate embedded assets under `OUT_DIR` so crate packaging and publishing
  can verify the `lahak-core` and `lahak-admin` build scripts.
- Update the Cargo Generate commands for cargo-generate 0.26: the template
  subfolder is positional, and the removed `--no-workspace` flag is gone.
  The scaffolds now require cargo-generate 0.26 or newer.

## [0.1.0] - 2026-12-08

Initial public release.

### Added

- Opinionated `lahak::run!` entry point with layered TOML and `LAHAK_*`
  environment configuration, tracing, CLI dispatch, and a default server
  assembly.
- Reusable `lahak-core`, `lahak-auth`, `lahak-admin`, `lahak-assets-build`, and
  `lahak_derive` crates.
- Axum 0.8 routing with app-scoped URL roots, named routes, URL reversing,
  route introspection, and trailing-slash redirects.
- PostgreSQL-backed sessions, CSRF synchronizer tokens, production security
  headers, host validation, request body limits, safe redirects, and login rate
  limiting.
- Askama templates with `TemplateMeta`, flash messages, htmx, and bundled Pico
  CSS.
- `#[derive(LahakForm)]`, widget rendering, `validator` integration, and a
  CSRF-protected form extractor.
- Session-backed authentication with Django-compatible password hashes,
  pluggable backends, groups and permissions, staff and superuser flags, login,
  logout, and password reset with single-use tokens.
- A reusable admin site with typed CRUD modules, paginated lists with sorting,
  filters, date hierarchy, search, operation history, and built-in user and
  group administration.
- Explicit SQL through `sqlx` with app-owned, dependency-aware migrations and
  migration commands.
- Fluent-based internationalization with BCP 47 negotiation, optional or
  required language-prefixed URLs, RTL/LTR direction, and language switching.
- Provider-neutral email with SMTP, file, console, memory, and disabled
  backends.
- Build-time CSS minification, gzip sidecars, embedded assets, ETag/304
  caching, and `collect-static`.
- Project checks with stable IDs, deployment thresholds, and configurable
  failure levels.
- Cargo Generate templates for websites and app modules, plus a complete
  Getting Started tutorial, deployment guide, and landing page.

[Unreleased]: https://github.com/lahak-dev/lahak/compare/v0.12.0...HEAD
[0.12.0]: https://github.com/lahak-dev/lahak/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/lahak-dev/lahak/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/lahak-dev/lahak/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/lahak-dev/lahak/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/lahak-dev/lahak/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/lahak-dev/lahak/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/lahak-dev/lahak/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/lahak-dev/lahak/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/lahak-dev/lahak/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/lahak-dev/lahak/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/lahak-dev/lahak/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/lahak-dev/lahak/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/lahak-dev/lahak/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/lahak-dev/lahak/releases/tag/v0.1.0
