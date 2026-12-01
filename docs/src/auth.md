# Authentication

Lahak ships its own session-backed authentication layer instead of relying on
an external authentication crate. The host chooses one or more authentication
backends, and Lahak handles login, logout, session persistence, and permission
checks.

## User model

The built-in database backend stores users in the `users` table. Its fields
mirror Django's `AbstractUser` closely:

| Field | Notes |
| --- | --- |
| `id` | UUID primary key |
| `username` | Unique, at most 150 characters; letters, digits and `@/./+/-/_` |
| `first_name`, `last_name` | Optional, at most 150 characters each |
| `email` | Required and unique (Lahak-specific; Django's email is optional) |
| `password_hash` | Django-compatible encoded hash |
| `is_active` | Whether the account can log in |
| `is_admin` | Django's `is_staff`: may enter the admin site |
| `is_superuser` | Has every permission without explicit grants |
| `last_login` | Updated after a successful login |
| `created_at` | Displayed as Django's "date joined" |
| `updated_at` | Last profile update |
| `is_email_confirmed`, `properties` | Lahak-specific extras |

The admin presents `is_admin` as "Staff status" and `created_at` as "Date
joined", so the user forms match Django's user admin.

## Configure backends

Backends are configured when the host assembles its router. The default
`lahak::server` uses the built-in `DatabaseBackend`, which authenticates
against Lahak's `users` table. A custom host can construct the configuration
directly:

```rust,ignore
use std::sync::Arc;

use lahak::auth::backend::{AuthConfig, DatabaseBackend};

let auth_config = AuthConfig::single(Arc::new(DatabaseBackend::new(db_pool.clone())));
```

Applications using the default server do not need to install the auth layer
themselves. For a custom router, install the authentication middleware
together with the session layer. Axum applies the last added layer first, so
add the session layer after the auth layer:

```rust,ignore
use axum::middleware;

let app = Router::new()
    // routes and other layers ...
    .layer(middleware::from_fn_with_state(
        auth_config,
        lahak::auth::session::load_auth_session,
    ))
    .layer(session_layer);
```

`load_auth_session` reads the backend name and user id from the session, loads
the user through the recorded backend, verifies the stored password hash, and
inserts an `AuthSession` into the request extensions. It also exposes the
user to shared templates through `TemplateUser`.

## Login hardening

The login form limits username and password lengths before authentication, and
nonexistent usernames are checked against a dummy hash with the same hasher and
work factor as real passwords so response timing does not reveal whether a
username exists. Password forms require at least eight characters.

Lahak also applies an in-process login rate limit. By default a key (client
address plus normalized username) is locked for five minutes after ten failed
attempts, and the process has a global budget of 120 login attempts per minute.
Blocked attempts receive `429 Too Many Requests` with a `Retry-After` header.
The limiter is per process, not distributed: put a rate limit in front of
`/auth/login` (and the admin login flow) at the reverse proxy or gateway as
well, and monitor failed login and authorization events.

The default server serves with connection information so the limiter can key by
client address. Custom hosts using `lahak::build_application` should serve the
router with `into_make_service_with_connect_info::<SocketAddr>()`; otherwise the
limiter falls back to the username-only key. When the application is behind a
proxy, apply the proxy's own rate limit rather than trusting client-supplied
forwarded headers.

Custom hosts can tune the thresholds:

```rust,ignore
use std::sync::Arc;
use std::time::Duration;
use lahak::auth::backend::AuthConfig;
use lahak::auth::rate_limit::LoginRateLimiter;

let auth_config = AuthConfig::single(backend).with_login_limiter(Arc::new(
    LoginRateLimiter::new(
        10,                       // failures per key
        Duration::from_secs(300), // observation window
        Duration::from_secs(300), // lockout
        120,                      // global attempts per process
        Duration::from_secs(60),
    ),
));
```

## Multiple backends

Backends are tried in order. The first backend that returns a user wins, and
its name is recorded in the session so that later requests use the same backend
to load the user:

```rust,ignore
let auth_config = AuthConfig::new(vec![
    Arc::new(LdapBackend::new(/* ... */)),
    Arc::new(DatabaseBackend::new(db_pool.clone())),
]);
```

A backend should return `Ok(None)` when the credentials do not match, so the
next backend can be tried. Return an error only when the backend itself failed;
an error aborts the login instead of silently trying the next backend.

Backend names must be unique and stable. They are stored in sessions, so
changing a name logs out existing sessions for that backend.

## Custom backends

Implement `AuthBackend` to add a custom authentication mechanism. Only
`name`, `authenticate`, and `get_user` are required:

```rust,ignore
use lahak::auth::async_trait;
use lahak::auth::{AuthBackend, AuthError, Credentials, User, Uuid};

struct MyBackend;

#[async_trait]
impl AuthBackend for MyBackend {
    fn name(&self) -> &str {
        "my-backend"
    }

    async fn authenticate(
        &self,
        credentials: &Credentials,
    ) -> Result<Option<User>, AuthError> {
        // Return Ok(None) when the credentials don't match this backend.
        todo!()
    }

    async fn get_user(&self, user_id: Uuid) -> Result<Option<User>, AuthError> {
        // Load the local Lahak user for an existing session.
        todo!()
    }
}
```

Backends must return a Lahak `User`, because users, admin access, and the
built-in permission tables are all keyed by that record. An external provider
such as OIDC or LDAP should resolve the external identity to a local user
(either by linking an existing user or provisioning one).

Wrap backend-specific errors with `AuthError::backend(error)`.

Backends may also override `record_login` to persist login metadata. The
database backend uses it to update `last_login`. The default implementation
does nothing, and a failure is logged without blocking the login.

## Permissions

Authorization is part of the same backend contract. The default implementation
grants nothing, so authentication-only backends do not need to implement it:

```rust,ignore
async fn get_all_permissions(
    &self,
    user: &User,
) -> Result<HashSet<Permission>, AuthError> {
    // Return permissions supplied by this backend.
    todo!()
}
```

`get_all_permissions` is called at most once per backend per request. A backend
may override `has_perm` with a more efficient lookup.

`AuthSession` unions permissions across all configured backends:

```rust,ignore
if auth_session.has_perm(&Permission::from("user_view")).await? {
    // ...
}
```

Superusers always have every permission. `is_admin` and `is_superuser` remain
local flags on `User`; the admin site gate uses them, while per-model checks use
the backend permission union.

Backend errors during a permission check are treated as a denial by the admin
authorizer.

## Logging in and out

The built-in routes at `/auth/login` and `/auth/logout` use the configured
backends. `GET /auth/logout` renders a confirmation form; the actual logout is
a CSRF-protected `POST /auth/logout`. After a successful logout, Lahak redirects
to `/auth/login?logged_out=true`, which displays a confirmation message, and
sets `Clear-Site-Data`. The session cookie is named `lahak_session` in
development and `__Host-lahak_session` in production, with `Secure`, `HttpOnly`,
`SameSite=Strict`, and `Path=/`.

The routes are also named `auth:login` and `auth:logout` for use with
`reverse()` and the template `urls::url` filter. See
[Named routes and URL reversing](urls.md).

The login page accepts a `next` query parameter and carries it through the form
as a hidden field. After a successful login, Lahak redirects to that target when
it is a local path, otherwise to `/`. Absolute URLs, protocol-relative URLs, and
other non-local targets are ignored. The shared layouts add the current page as
`next`, and redirects from the admin guard preserve the requested admin URL.

In application code, use the `AuthSession` extractor:

```rust,ignore
use lahak::auth::{AuthSession, Credentials};

async fn handler(mut auth_session: AuthSession) -> Result<(), AuthError> {
    if let Some(user) = auth_session
        .authenticate(Credentials::new("alice", "secret"))
        .await?
    {
        auth_session.login(&user).await?;
    }
    Ok(())
}
```

For flows that do not use username/password credentials, resolve the user and
log them in explicitly:

```rust,ignore
auth_session.login_with("oidc", &user).await?;
```

Logging in cycles the session id to mitigate session fixation. Logging out
flushes the session. Sessions are invalidated automatically when the user's
password hash changes, when the user becomes inactive, or when the backend that
created the session is removed from the configuration.

## Password reset

The built-in routes implement an email-based password reset flow:

| Route | Purpose |
| --- | --- |
| `GET /auth/password-reset` | Render the email address form. |
| `POST /auth/password-reset` | Send a reset link when the account exists. |
| `GET /auth/password-reset/confirm?token=…` | Render the new password form. |
| `POST /auth/password-reset/confirm` | Set the password and consume the token. |

The routes are named `auth:password_reset` and
`auth:password_reset_confirm`. The login page links to the request form.

Reset tokens are random 256-bit values. Only a SHA-256 hash is stored in
`lahak_password_reset_tokens`, so a database leak does not expose usable links.
Tokens are single use, expire after one hour, and issuing a new token
invalidates earlier tokens for the same user. Redeeming a token changes the
password and consumes the token in one transaction. Because the password hash
changes, every existing session for that user is invalidated.

The request endpoint returns the same confirmation page whether or not the
email belongs to an account, so it cannot be used to enumerate users. Only
active accounts receive mail. Requests share the login rate limiter's global
budget.

The email link is built from `application.base_url`. Set it to the public
origin visitors use:

```toml
[application]
base_url = "https://example.com"
```

In development the default `console` email backend prints the message,
including the reset link, to standard output. Configure the `[email]` section to
deliver real mail in production.
