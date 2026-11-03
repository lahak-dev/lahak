# Lahak

Opinionated web development framework

## Workspace crates

The reusable pieces are split into workspace crates:

- `lahak-core` — configuration, application registration, built-in CLI commands, admin module contract, forms, widgets, and shared HTTP helpers
- `lahak-auth` — authentication, users, permissions, routes, auth CLI commands, and built-in user/group admin modules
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
