# Changelog

All notable changes to Lahak are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Lahak is pre-1.0, so minor releases may contain breaking API changes.

## [Unreleased]

### Added

- Add a light/dark theme toggle to the generated site, demo site, auth pages,
  and admin site. Pages follow the operating system color scheme by default and
  remember an explicit choice in `localStorage`.

### Changed

- Isolate the admin site's assets: admin pages now load their own Pico CSS,
  base stylesheet, and admin stylesheet from `/static/admin/` instead of
  sharing site assets from `/css/`, `/js/`, or `/static/auth/`. The admin no
  longer loads htmx, which it did not use.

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

[Unreleased]: https://github.com/lahak-dev/lahak/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/lahak-dev/lahak/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/lahak-dev/lahak/releases/tag/v0.1.0
