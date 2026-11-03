# Lahak

Opinionated web development framework

## Workspace crates

The reusable pieces are split into workspace crates:

- `lahak-core` — configuration, application registration, admin module contract, forms, widgets, and shared HTTP helpers
- `lahak-auth` — authentication, users, permissions, routes, auth CLI commands, and built-in user/group admin modules
- `lahak-admin` — the reusable admin site and module framework
- `lahak_derive` — procedural macros used by the framework

The application registers its built-in CLI commands and handlers together in
`src/cli_commands.rs`; shared command functionality lives in `lahak-core`.
Feature crates contribute their own commands through `AppRegistration`; for
example, `lahak-auth` provides `create-user`.

The application enables admin by default. Build it without admin routes with:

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
