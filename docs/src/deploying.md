# Deploying

A Lahak application builds to a single binary. Askama templates, embedded static
assets, and migration SQL are compiled into it, so the release artifact does not
need the source tree. The process still needs a PostgreSQL database, its
configuration, and a writable directory only if you use a backend such as the
file email backend.

This chapter describes a straightforward Linux deployment: a release binary
running as a systemd service behind nginx. Adjust the paths, user, and service
manager to your environment. The example files live in the repository:

- [`deploy/systemd/lahak.service.example`](https://github.com/lahak-dev/lahak/blob/main/deploy/systemd/lahak.service.example)
- [`deploy/systemd/lahak.env.example`](https://github.com/lahak-dev/lahak/blob/main/deploy/systemd/lahak.env.example)
- [`deploy/nginx/lahak-app.conf.example`](https://github.com/lahak-dev/lahak/blob/main/deploy/nginx/lahak-app.conf.example)

The examples use `my-site` as the project name and `/srv/my-site` as the
deployment root.

## 1. Set production configuration

Start from the [configuration reference](configuration.md) and set at least the
following production values. Keep the secret key and database password out of
the TOML file; provide them through environment variables or a secret manager.

```toml
[application]
host = "127.0.0.1"
port = 8000
base_url = "https://example.com"
site_name = "Example"
debug = false
production = true
allowed_hosts = ["example.com", "www.example.com"]

[database]
host = "db.example.com"
port = 5432
username = "my_site"
password = "" # provide with LAHAK_DATABASE__PASSWORD
database_name = "my_site"
require_tls = true
verify_tls = true

[email]
backend = "smtp"
from = "Example <no-reply@example.com>"
host = "smtp.example.com"
port = 587
username = "smtp-user"
password = "" # provide with LAHAK_EMAIL__PASSWORD
tls = "starttls"

[staticfiles]
output_dir = "/srv/my-site/staticfiles"
```

- `production = true` enables secure session cookies, production security
  headers, and the deployment check behavior.
- `debug = false` keeps the debug flag off for templates; production already
  disables development live reload.
- `base_url` must be the public HTTPS origin. Password reset links use it, and
  the deployment check warns when it is not HTTPS.
- `allowed_hosts` should list the public host names. If you leave it empty, the
  reverse proxy must reject unexpected `Host` headers instead. See
  [Host validation](configuration.md#host-validation).
- Set `database.require_tls` and `database.verify_tls` for a remote database.
- Configure a real email backend. The console, file, memory, and disabled
  backends are development defaults and are reported by the deployment checks.

Generate a secret key with a CSPRNG:

```shell
openssl rand -hex 32
```

Store it as `LAHAK_APPLICATION__SECRET_KEY`. Production startup fails when the
key is missing or shorter than 32 bytes. See
[Secret key and rotation](configuration.md#secret-key-and-rotation).

Verify the merged configuration before starting the service:

```shell
my-site -c /etc/my-site/lahak.toml dump-config
```

`dump-config` masks the secret key and passwords.

## 2. Build the release binary

From the project root:

```shell
cargo build --release
```

The binary is `target/release/<bin-name>`. For a generated site, the name is the
project name. These examples call it `my-site`; substitute the path to the
release binary if it is not on `PATH`. Use `--locked` when `Cargo.lock` is
committed. Build for the same target architecture as the server, or cross-compile
with the matching Rust target.

Templates and assets are compiled in, so changing a template or asset requires a
new build. No source tree, Cargo, or Node.js toolchain is needed on the server.

The binary also fits a minimal container image. Mount the configuration or
provide `LAHAK_*` variables, and set `application.host = "0.0.0.0"` when nginx
runs in another container.

## 3. Prepare PostgreSQL

Create the database and role, and make sure the role can run the application's
migrations. The server also migrates its session table at startup, so the role
used by `run-server` needs permission to create that table on first start.

Apply migrations with the release binary:

```shell
my-site show-migrations
my-site migrate
```

`run-server` does not apply app migrations. Run `migrate` once per deploy, before
starting or restarting the service, rather than from every instance's startup
script.

Back up the database before a schema-changing deploy. Migrations are applied
forward only; there is no rollback command, even when a migration defines
reversible SQL. The runner validates applied checksums, so do not edit a
migration after it has run.

Use `check --database` against staging or a copy to see pending migrations before
the deploy. See [Project checks](checks.md).

## 4. Collect static assets (optional)

By default the application serves its embedded assets itself: `/css/...`,
`/js/...`, `/static/<app-id>/...`, and the isolated admin assets under
`/static/admin/...`. They are gzip-aware and use ETags. For a larger site, or to
let nginx serve them without hitting the application, export them:

```shell
my-site collect-static --destination /srv/my-site/staticfiles
```

Create the destination first if it does not exist. The systemd step below creates
it for the service user; if you collect assets as a different user, make sure
that user can write to the directory.

`collect-static` mirrors the URL paths and writes `.gz` sidecars. The destination
can also be set with `[staticfiles].output_dir`; `--dry-run` lists the files
without writing them. Re-run the command on every deploy so nginx does not serve
stale assets, and only enable the static locations in the nginx example when you
use this step.

## 5. Run under systemd

Install the binary, configuration, and environment file:

```shell
sudo useradd --system --user-group --home /srv/my-site --shell /usr/sbin/nologin lahak
sudo install -d -o root -g root /srv/my-site/bin
sudo install -d -o lahak -g lahak /srv/my-site/staticfiles
sudo install -m 0755 target/release/my-site /srv/my-site/bin/my-site
sudo install -d -m 0750 -o root -g lahak /etc/my-site
sudo install -m 0640 -o root -g lahak config/production.toml /etc/my-site/lahak.toml
sudo install -m 0600 -o root -g root deploy/systemd/lahak.env.example /etc/my-site/lahak.env
sudo install -m 0644 deploy/systemd/lahak.service.example /etc/systemd/system/my-site.service
```

Edit `/etc/my-site/lahak.env` and fill in the secret key and database password.
systemd reads `EnvironmentFile` as root before dropping privileges, so the file
can remain owned by root with mode `0600`.

Adjust `User`, `Group`, `WorkingDirectory`, `ExecStart`, and `EnvironmentFile` in
the unit if your paths differ. Then:

```shell
sudo systemctl daemon-reload
sudo systemctl enable --now my-site
sudo systemctl status my-site
sudo journalctl -u my-site -f
```

The unit restarts on failure and stops with `SIGTERM`, which Lahak handles
gracefully. Logging goes to standard output, and therefore journald, with the
default `info` level; set `RUST_LOG` to change it.

Do not add `migrate` to `ExecStartPre`. Keep migrations in the deploy step so a
restart does not re-run them and so a migration failure does not put the service
into a restart loop.

For multiple instances, give each its own port and unit, put them in the nginx
`upstream`, and ensure every instance uses the same secret key, fallback set, and
database. Sessions are stored in PostgreSQL, so no sticky sessions are required.

## 6. Put nginx in front

Copy `deploy/nginx/lahak-app.conf.example` to
`/etc/nginx/sites-available/my-site.conf`, adjust `server_name`, certificate
paths, and the upstream address, then enable it:

```shell
sudo ln -s /etc/nginx/sites-available/my-site.conf /etc/nginx/sites-enabled/my-site.conf
sudo nginx -t
sudo systemctl reload nginx
```

The example:

- redirects HTTP to HTTPS and `www` to the apex;
- proxies to the application on `127.0.0.1:8000`;
- preserves the original `Host` header for `allowed_hosts`;
- sets `client_max_body_size` to match the default 2 MiB request body limit;
- rate-limits the login endpoint, including language-prefixed URLs, at the
  proxy.

Lahak adds its own security headers when `application.production = true`; the
example does not duplicate them. If you add headers at the proxy too, keep them
consistent.

Lahak's built-in login limiter is per process. Behind a proxy, the application
sees the proxy address as the client address, so per-client rate limiting belongs
at nginx or another gateway. The sample includes a starting point.

The site scaffold exposes `/health-check` for liveness checks. Use it for
monitoring or a load balancer.

## Startup checks

`run-server` runs non-database checks before binding. With `production = true`,
it also runs deployment-only checks. Errors stop startup. Warnings are printed
but do not stop it unless you pass `--strict`:

```shell
/srv/my-site/bin/my-site run-server --strict
```

Use `--skip-checks` only when checks run somewhere else in the deploy pipeline.
Silence checks that the proxy handles, such as `lahak.security.W007` and
`lahak.auth.W001`, with `[checks].silenced`. See [Project checks](checks.md).

## Deploy checklist

For each release:

1. Build the release binary from the tag or commit you intend to run.
2. Back up PostgreSQL.
3. Run `my-site check --deploy` with the production environment. Use
   `--fail-level warning` in CI if warnings should block the release.
4. Run `my-site migrate`.
5. Run `my-site collect-static ...` if nginx serves assets.
6. Install the binary and configuration, then restart the service.
7. Check `/health-check`, the login page, and the admin.
8. Watch `journalctl -u my-site` for startup errors.

Keep the previous binary until the new version has served traffic successfully.
Because migrations are forward-only, a code rollback may also require restoring
the database backup.
