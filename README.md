# Lahak

Opinionated web development framework

## Workspace crates

The reusable pieces are split into workspace crates:

- `lahak-core` — configuration, application registration, built-in CLI
  commands, admin module contract, forms, widgets, and shared HTTP helpers
- `lahak-auth` — authentication, users, permissions, routes, and auth CLI
  commands; built-in user and group admin modules
- `lahak-admin` — the reusable admin site and module framework
- `lahak_derive` — procedural macros used by the framework

Built-in commands are registered by `lahak-core`; the host registers
`run-server` alongside them because it owns server construction. Feature crates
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
