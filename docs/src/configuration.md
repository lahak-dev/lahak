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

[database]
host = "localhost"
port = 5432
username = "postgres"
password = "secret"
database_name = "example"
require_tls = false

[i18n]
language = "en-US"
supported_languages = ["en-US", "he"]
direction = "ltr"

[staticfiles]
output_dir = "public"

[checks]
silenced = []
```

## Reference

### `[application]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `host` | string | `"127.0.0.1"` | Interface the HTTP server binds to. |
| `port` | integer | `8000` | Port the HTTP server binds to. |
| `base_url` | string | `"http://127.0.0.1"` | Public base URL reserved for features that need absolute URLs. Lahak does not currently consume this value. |
| `site_name` | string | `"Lahak"` | Site name exposed to templates through `TemplateMeta`. |
| `debug` | boolean | `true` | Debug flag exposed to templates through `TemplateMeta`. |
| `production` | boolean | `false` | Marks the host as running in production. The demo and site scaffolds use it to add production-only security headers. |
| `secret_key` | string | unset | Master signing secret for CSRF and future signed values. Required in production; must be at least 32 bytes. Development uses a random per-process value when unset. |
| `secret_key_fallbacks` | array of strings | `[]` | Previous master secrets accepted only for verification during rotation. Requires `secret_key`; each entry must be at least 32 bytes. |
| `admin_url` | string | `"/admin"` | URL prefix where the host mounts the admin site. |
| `append_slash` | boolean | `true` | Redirect between registered route paths with and without a trailing slash. See [Trailing slashes](app_registration.md#trailing-slashes). |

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

### `[database]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `host` | string | `"localhost"` | PostgreSQL host. |
| `port` | integer | `5432` | PostgreSQL port. |
| `username` | string | `"postgres"` | PostgreSQL user. |
| `password` | string | `""` | PostgreSQL password. |
| `database_name` | string | `"lahak"` | Database used by the application, migrations, and session store. |
| `require_tls` | boolean | `false` | Require an encrypted PostgreSQL connection. When `false`, SQLx prefers TLS but permits a plaintext fallback; when `true`, the connection fails if TLS is unavailable. |

Lahak connects with SQLx using its Rustls TLS backend and the operating system's
certificate roots. `require_tls = true` requires encryption but does not verify
the server certificate. Certificate verification would require a future
setting for the PostgreSQL SSL mode and a CA certificate.

### `[i18n]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `language` | string | `"en-US"` | Default language when a request does not select a supported language. |
| `supported_languages` | array of strings | `["en-US", "he"]` | Languages the application can serve, using BCP 47 identifiers. |
| `direction` | string | `"ltr"` | Default text direction. Lahak selects `rtl` automatically for right-to-left languages. |

See [Internationalization](i18n.md#configuration) for language selection and
catalog behavior.

### `[staticfiles]`

| Field | Type | Default | Description |
| --- | --- | --- | --- |
| `output_dir` | string or path | unset | Default destination for `collect-static`. The `--destination` option overrides it. |

See [Collecting Static Assets](cli_commands.md#collecting-static-assets) for
asset collection behavior.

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
