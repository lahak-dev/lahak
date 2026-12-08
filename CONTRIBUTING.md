# Contributing

Thanks for helping improve Lahak.

## Prerequisites

- Rust 1.94.0 or newer (the workspace MSRV);
- PostgreSQL 14 or newer for the integration tests.

The tests use `localhost:5432`, user `postgres`, and no password by default.
Override the connection with `LAHAK_DATABASE__*` variables, or point
`LAHAK_SETTINGS` at a TOML configuration file. The test harness creates and
drops a temporary database, so the configured role must be allowed to create
and drop databases.

## Before opening a pull request

Run the same checks as CI:

```shell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features
mdbook build docs
```

If you changed dependencies, also run:

```shell
cargo audit
cargo deny check
```

## Pull requests

- Keep changes focused and include tests for behavior changes.
- Update the documentation and `CHANGELOG.md` when user-facing behavior
  changes.
- Preserve the framework's secure defaults; call out any change that relaxes
  validation, authorization, or cookie/header behavior.
- New public items need documentation. The workspace enables
  `#![warn(missing_docs)]`.
- By submitting a contribution you agree to license it under the project's
  MIT OR Apache-2.0 terms.

## Security issues

Do not open a public issue for a vulnerability. Follow [SECURITY.md](SECURITY.md).

## Releasing

Maintainers should follow [RELEASING.md](RELEASING.md).
