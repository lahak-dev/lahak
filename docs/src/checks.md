# Project checks

Lahak can inspect a project for common configuration and deployment problems:

```shell
lahak check
lahak check --deploy
lahak check --tag security
lahak check --list-tags
lahak check --fail-level warning
lahak check --database
```

`check` runs configuration checks by default. `--deploy` adds deployment-only
security checks. `--database` opts into database connectivity and pending
migration checks. `run-server` runs non-database checks before binding unless
`--skip-checks` is supplied. Use `run-server --strict` to run deployment checks
and fail on warnings as well as errors.

Messages have a stable ID, a severity, and an optional hint:

```text
WARNING lahak.security.W003: database.require_tls is false
  hint: Require TLS for database connections in deployment.
```

The default failure level is `error`. `--fail-level` accepts `debug`, `info`,
`warning`, `error`, or `critical`, and causes a non-zero exit when a message
reaches that level.

## Tags

Available tags include:

- `config`
- `security`
- `admin`
- `auth`
- `database`
- `migrations`
- `deploy`

Checks with the `deploy` tag only run when `--deploy` is used.

## Silencing checks

Checks that are intentionally handled by the deployment environment can be
suppressed by ID:

```toml
[checks]
silenced = ["lahak.security.W003", "lahak.security.W007"]
```

Silencing a check does not change its severity; it only removes it from output.

## Built-in checks

| ID | Default | Description |
| --- | --- | --- |
| `lahak.config.E001` | always | Invalid app registrations, duplicate IDs, or duplicate CLI commands |
| `lahak.config.E002` | always | Invalid `admin_url` |
| `lahak.config.E003` | always | Invalid `[email]` configuration |
| `lahak.config.E004` | always | Invalid i18n language URL prefixes or a collision with an app/framework route |
| `lahak.config.W001` | deploy | `production` is false |
| `lahak.config.W002` | deploy | `debug` is true |
| `lahak.config.W003` | deploy | `base_url` is not HTTPS |
| `lahak.config.W004` | always | Invalid or duplicate i18n language/direction settings |
| `lahak.config.W005` | always | `i18n.supported_languages` is empty |
| `lahak.config.W006` | deploy | `email.backend` is console, file, or memory |
| `lahak.config.W007` | deploy | Email delivery is disabled |
| `lahak.config.W008` | deploy | SMTP is configured with `email.tls = "none"` |
| `lahak.security.E001` | always/deploy | Master secret is missing, too short, or weak |
| `lahak.security.E002` | always | Fallback secrets are configured without a current secret |
| `lahak.security.W002` | always | A fallback secret is weak |
| `lahak.security.W003` | deploy | Database TLS is not required |
| `lahak.security.W004` | deploy | Database TLS does not verify the server certificate |
| `lahak.security.W005` | deploy | CSP is missing required directives |
| `lahak.security.W006` | deploy | `Clear-Site-Data` is sent on ordinary responses |
| `lahak.security.W007` | deploy | `allowed_hosts` is empty; Host validation is delegated to the proxy |
| `lahak.admin.E001` | always | Empty or duplicate admin model names |
| `lahak.admin.W001` | always | Admin model has no list columns |
| `lahak.admin.W002` | always | Admin model has no default ordering |
| `lahak.admin.W003` | always | Admin page size is outside the safe range |
| `lahak.admin.W004` | always | Admin model has no matching model permissions |
| `lahak.admin.W005` | always | Admin URL may collide with an app route root |
| `lahak.admin.W006` | always | Empty or duplicate admin filter key |
| `lahak.auth.W001` | deploy | Admin login rate limiting is per process; enforce at the proxy |
| `lahak.database.E001` | `--database` | Database connectivity check failed |
| `lahak.migrations.E001` | always | Invalid migration graph, IDs, or version collisions |
| `lahak.migrations.E002` | `--database` | Migration state could not be inspected |
| `lahak.migrations.W001` | `--database` | Pending migrations exist |

Database checks are opt-in because they require a live database. Use
`--database` with a disposable test or staging database, not production.
Migration graph validation runs without a database; pending-migration and
checksum inspection require `--database`.

The checks are intentionally a low-hanging-fruit checklist, not a substitute
for an application security review. SQL injection, XSS, authorization logic,
and upload handling still require code review and tests.

For the full production sequence around these checks, see
[Deploying](deploying.md).

## App-provided checks

Apps can contribute checks through their registration:

```rust,ignore
AppRegistration::new("blog", "/blog", routes)
    .with_check(BlogChecks);
```

The check implements `lahak::core::checks::Check`:

```rust,ignore
use async_trait::async_trait;
use lahak::core::checks::{Check, CheckContext, CheckLevel, CheckMessage};

struct BlogChecks;

#[async_trait]
impl Check for BlogChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["config"]
    }

    async fn run(&self, _context: &CheckContext<'_>) -> Vec<CheckMessage> {
        vec![CheckMessage::new(
            CheckLevel::Warning,
            "blog.W001",
            "example warning",
        )
        .hint("explain how to fix it")]
    }
}
```
