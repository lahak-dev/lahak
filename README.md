# Lahak

Opinionated web development framework

Website: <https://lahak.dev> · Documentation: <https://docs.lahak.dev>

## Requirements

Lahak requires Rust 1.94.0 or newer.

## Workspace crates

The reusable pieces are split into workspace crates:

- `lahak` — opinionated entry point: configuration, tracing, CLI dispatch,
  default server assembly, and re-exports of the framework crates
- `lahak-core` — configuration, application registration, built-in CLI
  commands, admin module contract, forms, widgets, and shared HTTP helpers
- `lahak-auth` — authentication, users, permissions, routes, and auth CLI
  commands; built-in user and group admin modules
- `lahak-admin` — the reusable admin site and module framework
- `lahak_derive` — procedural macros used by the framework

Applications normally depend on `lahak` and start with a single call:

```rust
fn main() -> Result<(), lahak::Error> {
    lahak::run(my_app::register_apps)
}
```

`lahak::run` loads configuration, initializes tracing, registers core, app, and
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
are workspace crates under `crates/`. To run the demo website:

```shell
cargo watch -x 'run -p lahak-demo -- run-server'
```

## Scaffolding

The `scaffolds/` directory contains Cargo Generate templates for a standalone
website and app modules. See the [scaffolding guide](docs/src/scaffolding.md)
for usage and registration instructions.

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

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

Bundled third-party assets and their notices are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Dependency licenses can be checked with [cargo-deny](https://github.com/EmbarkStudios/cargo-deny):

```shell
cargo install cargo-deny
cargo deny check licenses
```
