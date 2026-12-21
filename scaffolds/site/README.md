# {{project-name}}

A website built with Lahak.

Documentation: <https://docs.lahak.dev>

Requires Rust 1.94.0 or newer.

## Run locally

The default settings connect to PostgreSQL at `localhost:5432`, using the
`postgres` user and the `lahak` database. Create that database first, or set
the `LAHAK_DATABASE__*` environment variables for your setup.

Apply migrations and start the server:

```shell
cargo run -- migrate
cargo run -- run-server
```

The site listens at <http://127.0.0.1:8000>.

For automatic rebuilds during development, install
[`cargo-watch`](https://crates.io/crates/cargo-watch) and run:

```shell
cargo install cargo-watch
cargo watch -x 'run -- run-server'
```

To use Lahak without the admin site, build with:

```shell
cargo check --no-default-features
```

## Deploy

Build with `cargo build --release` and follow the
[deployment guide](https://docs.lahak.dev/deploying.html) for migrations,
systemd, nginx, and a deploy checklist.

## Apps

Apps are Rust modules under `src/apps/`. To scaffold another app, use Lahak's
app template with `cargo-generate`, then add its module and registration to
`src/apps/mod.rs`.

## License

This project is licensed under `{{license}}`. Add the corresponding license
files and copyright notice for your project.
