# Lahak

Opinionated web development framework

## Workspace crates

The reusable pieces are split into workspace crates:

- `lahak-core` — configuration, application registration, forms, widgets, and shared HTTP helpers
- `lahak-auth` — authentication, users, permissions, routes, and auth CLI commands
- `lahak-admin` — the reusable admin site and module framework
- `lahak-auth-admin` — the optional user/group admin integration
- `lahak_derive` — procedural macros used by the framework

Core CLI commands (`run-server`, `dump-config`, `migrate`, and
`show-migrations`) are provided by `lahak-core`. Feature crates contribute
their own commands through `AppRegistration`; for example, `lahak-auth`
provides `create-user`. The root crate only wires the application together.

The application enables admin by default. Build it without admin routes and
the auth-admin crates with:

```shell
cargo check -p lahak --no-default-features
```

To run the project:

```shell
cargo watch -x 'run -- run-server'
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
