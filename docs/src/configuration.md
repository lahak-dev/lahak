# Configuration

Lahak loads configuration from built-in defaults, an optional TOML file, and
environment variables. Values from later sources override earlier ones.

## Loading order

1. **Built-in defaults** from `lahak-core`.
2. **Configuration file**, if one is selected.
3. **`LAHAK_*` environment variables**, which override file values.

The configuration file is selected in this order:

1. The `--config` / `-c` command-line option.
2. The `LAHAK_SETTINGS` environment variable.

Supported file extension is `.toml`. The file must exist when a path is
selected. Sections may be omitted; omitted values keep their defaults.

For example:

```shell
cargo run -- run-server --config config/dev.toml
LAHAK_SETTINGS=config/dev.toml cargo run -- run-server
```

## Environment variables

Environment variables use the `LAHAK` prefix. Nested keys are separated with a
double underscore, so `application.port` becomes
`LAHAK_APPLICATION__PORT`:

```shell
LAHAK_APPLICATION__HOST=0.0.0.0
LAHAK_APPLICATION__PORT=3000
LAHAK_APPLICATION__APPEND_SLASH=false
LAHAK_APPLICATION__SECRET_KEY=<random secret>
LAHAK_DATABASE__USERNAME=postgres
LAHAK_DATABASE__PASSWORD=secret
```

Boolean values use `true` and `false`. Scalar numeric and boolean values are
parsed into their configured types.

## Example configuration

```toml
[application]
host = "0.0.0.0"
port = 8000
base_url = "https://example.com"
site_name = "Example"
debug = false
production = true
secret_key = "<random secret provided by the environment or secret manager>"
secret_key_fallbacks = []
admin_url = "/admin"
append_slash = true
max_request_body_bytes = 2097152
allowed_hosts = ["example.com", "www.example.com"]

[database]
host = "localhost"
port = 5432
username = "postgres"
password = "secret"
database_name = "example"
require_tls = true
verify_tls = true

[i18n]
enabled = true
language = "en-US"
supported_languages = ["en-US", "he"]
direction = "ltr"
language_prefix = "none" # none | optional | required

[staticfiles]
output_dir = "public"

[checks]
silenced = []

[email]
backend = "smtp"
from = "Example <no-reply@example.com>"
host = "smtp.example.com"
port = 587
username = "smtp-user"
password = "secret"
tls = "starttls"
timeout_secs = 10
# file_path = "tmp/mail"
```

## Reference

### `[application]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `host` | string | `"127.0.0.1"` | Interface the HTTP server binds to. |
| `port` | integer | `8000` | Port the HTTP server binds to. |
| `base_url` | string | `"http://127.0.0.1"` | Public base URL used by features that need absolute URLs, such as password reset emails. |
| `site_name` | string | `"Lahak"` | Site name exposed to templates through `TemplateMeta`. |
| `debug` | boolean | `true` | Debug flag exposed to templates through `TemplateMeta`. |
| `production` | boolean | `false` | Marks the host as running in production. The demo and site scaffolds use it to add production-only security headers. |
| `secret_key` | string | unset | Master signing secret for CSRF and future signed values. Required in production; must be at least 32 bytes. Development uses a random per-process value when unset. |
| `secret_key_fallbacks` | array of strings | `[]` | Previous master secrets accepted only for verification during rotation. Requires `secret_key`; each entry must be at least 32 bytes. |
| `admin_url` | string | `"/admin"` | URL prefix where the host mounts the admin site. |
| `append_slash` | boolean | `true` | Redirect between registered route paths with and without a trailing slash. See [Trailing slashes](app_registration.md#trailing-slashes). |
| `max_request_body_bytes` | integer | `2097152` | Maximum request body size accepted by body extractors. Must be greater than zero. |
| `allowed_hosts` | array of strings | `[]` | Host names accepted by the built-in Host validation. Empty disables framework validation and leaves it to the deployment proxy. Ports are ignored for matching. |

### Secret key and rotation

`application.secret_key` is the master signing secret. Lahak derives
purpose-specific values from it with HKDF and distinct labels; CSRF currently
uses a derived cookie encryption/signing key and a derived form-token HMAC salt.
Production startup fails if the key is missing or shorter than 32 bytes.

Use a CSPRNG to generate at least 32 bytes and provide the value through the
environment or a secret manager. Do not commit it to a TOML file in the
repository. `dump-config` masks the key and fallbacks.

To rotate:

1. Add the old key to `secret_key_fallbacks` on every instance while keeping it
   as `secret_key`.
2. Deploy the new key as `secret_key` everywhere.
3. Keep the old key in fallbacks until the longest outstanding token lifetime
   has passed, then remove it.

All instances must share the same primary key and fallback set. CSRF fallback
verification is supported for outstanding CSRF forms; future signed values
should follow the same current-signs/fallbacks-verify rule.

### Host validation

When `application.allowed_hosts` is non-empty, Lahak rejects requests whose
`Host` header does not match one of the configured names. Matching is
case-insensitive, ignores a port, and accepts a trailing dot. IPv6 hosts keep
their brackets, for example `"[::1]"`.

An empty list disables framework validation and delegates Host checking to the
deployment proxy. Set at least the public host names in production, or silence
the `lahak.security.W007` check if the proxy enforces them.

### `[database]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `host` | string | `"localhost"` | PostgreSQL host. |
| `port` | integer | `5432` | PostgreSQL port. |
| `username` | string | `"postgres"` | PostgreSQL user. |
| `password` | string | `""` | PostgreSQL password. |
| `database_name` | string | `"lahak"` | Database used by the application, migrations, and session store. |
| `require_tls` | boolean | `false` | Require an encrypted PostgreSQL connection. When `false`, SQLx prefers TLS but permits a plaintext fallback; when `true`, the connection fails if TLS is unavailable. |
| `verify_tls` | boolean | `false` | Verify the PostgreSQL server certificate and hostname using SQLx `verify-full` and the system certificate roots. |

Lahak connects with SQLx using its Rustls TLS backend and the operating system's
certificate roots. Set `verify_tls = true` to require certificate and hostname
verification. Without it, `require_tls = true` encrypts the connection but does
not verify the server certificate.

### `[i18n]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `enabled` | boolean | `true` | Whether request language negotiation and the `/i18n/language` route are enabled. |
| `language` | string | `"en-US"` | Default language used for translation and when a request does not select a supported language. |
| `supported_languages` | array of strings | `["en-US", "he"]` | Languages the application can serve, using BCP 47 identifiers. |
| `direction` | string | `"ltr"` | Default text direction. Lahak selects `rtl` automatically for right-to-left languages. |
| `language_prefix` | string | `"none"` | Whether content URLs include a language segment: `none`, `optional`, or `required`. See [Language prefixes in URLs](i18n.md#language-prefixes-in-urls). |

See [Internationalization](i18n.md#configuration) for language selection and
catalog behavior.

### `[staticfiles]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `output_dir` | string or path | unset | Default destination for `collect-static`. The `--destination` option overrides it. |

See [Collecting Static Assets](cli_commands.md#collecting-static-assets) for
asset collection behavior.

### `[email]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `backend` | string | `"console"` | Delivery backend: `console`, `smtp`, `file`, `memory`, or `disabled`. |
| `from` | string | `"Lahak <no-reply@localhost>"` | Default sender when a message does not set one. |
| `host` | string | `"localhost"` | SMTP relay hostname. Required by the SMTP backend. |
| `port` | integer | unset | SMTP port. Defaults to 587 for STARTTLS, 465 for implicit TLS, or 25 for plain SMTP. |
| `username` | string | `""` | SMTP authentication username. |
| `password` | string | `""` | SMTP authentication password. Redacted by `dump-config`. |
| `tls` | string | `"starttls"` | `none`, `starttls`, or `implicit`. |
| `file_path` | string or path | unset | Directory used by the file backend. Created if missing. |
| `timeout_secs` | integer | unset | SMTP timeout in seconds. Must be greater than zero. |

See [Email](email.md) for backends, custom delivery, and test capture.

### `[checks]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `silenced` | array of strings | `[]` | Check IDs to suppress from `lahak check` and `run-server` output. |

See [Project checks](checks.md) for check IDs and command usage.

## Inspecting the effective configuration

Use the `dump-config` command to print the merged configuration:

```shell
cargo run -- dump-config
```

The output is TOML. Passwords are replaced with `********`. Unset optional
values, such as `staticfiles.output_dir`, are omitted.
