# Releasing

This is the checklist for a Lahak release. The first public release is
`0.1.0`.

## Pre-flight

1. Confirm the version is consistent in `Cargo.toml` (`[workspace.package]`),
   `scaffolds/site/cargo-generate.toml`, `website/index.html`, and
   `website/assets/img/og.svg`. Update the `cargo generate --tag ...` commands
   in `README.md`, the docs, and the website as well.
2. Update `CHANGELOG.md`: move the entries out of `Unreleased` into the release
   section and set the date.
3. Make sure the working tree is clean and `main` is pushed.
4. Wait for CI on `main` to pass. It runs fmt, clippy, tests with PostgreSQL,
   MSRV, rustdoc, mdBook, and `cargo deny`.

## Local verification

```shell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features --locked
cargo audit
cargo deny check
mdbook build docs
```

## Publish the crates

Publish in dependency order. Wait until the new version is visible in the
crates.io index before publishing the next crate; dependent packages verify
against the registry, not the local path.

```shell
cargo publish -p lahak-assets-build
cargo publish -p lahak_derive
cargo publish -p lahak-core
cargo publish -p lahak-admin
cargo publish -p lahak-auth
cargo publish -p lahak
```

Run `cargo publish --dry-run -p <crate>` first if you want a local check.

## Tag and release

```shell
git tag -a v0.1.0 -m "Lahak 0.1.0"
git push origin v0.1.0
```

Create a GitHub release from the tag, using the matching `CHANGELOG.md`
section as the body.

## Verify the published path

Generate a site from the public repository and build it against the published
crates (not local paths):

```shell
cargo generate --git https://github.com/lahak-dev/lahak \
  --tag v0.1.0 --name smoke-test scaffolds/site
cd smoke-test
cargo run -- migrate
cargo run -- run-server
```

Then check:

- <https://crates.io/crates/lahak> and the five related crates resolve;
- docs.rs builds `lahak`, `lahak-auth` (with the `admin` feature), and
  `lahak-admin`;
- the generated site serves the homepage and completes a login;
- <https://lahak.dev> and <https://docs.lahak.dev> still serve the latest
  content.

## Publish the docs

The docs and landing page are deployed manually:

```shell
rsync -a --delete --exclude README.md website/ meirkriheli.com:/srv/lahak.dev/
rsync -a --delete docs/book/ meirkriheli.com:/srv/docs.lahak.dev/
```

See `website/README.md` for the nginx, certificate, and DNS runbook.
