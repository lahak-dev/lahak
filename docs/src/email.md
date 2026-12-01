# Email

Lahak composes email with a provider-neutral `EmailMessage` and delivers it
through a pluggable `EmailBackend`. The built-in SMTP and file backends use
[lettre](https://crates.io/crates/lettre); the console and memory backends are
implemented by Lahak.

Email configuration is optional. The default backend is `console`, which prints
formatted messages instead of sending them.

## Configuration

```toml
[email]
backend = "smtp"
from = "Example <no-reply@example.com>"

# SMTP settings
host = "smtp.example.com"
port = 587
username = "smtp-user"
password = "secret"
tls = "starttls"
timeout_secs = 10

# File backend settings
# file_path = "tmp/mail"
```

| Field | Default | Description |
| --- | --- | --- |
| `backend` | `console` | `console`, `smtp`, `file`, `memory`, or `disabled`. |
| `from` | `Lahak <no-reply@localhost>` | Default sender when a message does not set one. |
| `host` | `localhost` | SMTP relay hostname. Required by the SMTP backend. |
| `port` | unset | SMTP port. Defaults to 587 for STARTTLS, 465 for implicit TLS, or 25 for plain SMTP. |
| `username` | empty | SMTP authentication username. |
| `password` | empty | SMTP authentication password. Redacted by `dump-config`. |
| `tls` | `starttls` | `none`, `starttls`, or `implicit`. |
| `file_path` | unset | Directory used by the file backend. Created if missing. |
| `timeout_secs` | unset | SMTP timeout in seconds. Must be greater than zero. |

Environment variables use the usual `LAHAK_` prefix:

```shell
LAHAK_EMAIL__BACKEND=smtp
LAHAK_EMAIL__HOST=smtp.example.com
LAHAK_EMAIL__USERNAME=smtp-user
LAHAK_EMAIL__PASSWORD=secret
LAHAK_EMAIL__FROM='Example <no-reply@example.com>'
```

The `console`, `file`, and `memory` backends are intended for development and
testing. The deploy check warns when one of them is selected for a production
deployment, and when email is explicitly disabled. The configured `memory`
backend captures messages internally; tests that need to inspect them should
use `Mailers::memory()` to obtain the matching `Inbox`.

## Sending a message

```rust
use lahak::mail::EmailMessage;
use lahak::prelude::*;

async fn send_welcome(state: &AppState, to: &str) -> Result<(), lahak::mail::EmailError> {
    let message = EmailMessage::builder()
        .to(to)
        .subject("Welcome to Lahak")
        .text("Thanks for signing up.")
        .html("<p>Thanks for signing up.</p>")
        .header("List-Unsubscribe", "<mailto:unsubscribe@example.com>")
        .build()?;

    state.mailers.default().send(message).await?;
    Ok(())
}
```

`EmailMessage` supports:

- typed `from`, `to`, `cc`, `bcc`, and `reply_to` addresses
- plain text and HTML alternatives
- extra headers, with address, MIME, and transport-managed headers rejected
- `recipients()` and `body_contains()` helpers

Messages are built with private fields and a builder. Additional features,
such as attachments or provider-specific options, can be added without changing
backend implementations.

Subjects and header values reject control characters; tab is allowed. Use
`.header()` only for trusted values. If an application accepts header names or
values from users, validate them against an explicit allowlist: many semantic
headers that Lahak does not manage, such as `In-Reply-To`, `List-*`, and
`Precedence`, can still affect how clients display, thread, or filter a message.

The sender defaults to the mailer's configured `from` address. A message can
override it with `EmailMessage::builder().from(...)`.

## Backends

| Backend | Use |
| --- | --- |
| `console` | Development. Prints formatted messages to standard output. |
| `smtp` | Production delivery through an SMTP relay. |
| `file` | Writes `.eml` files and envelope JSON. Useful for inspection. |
| `memory` | Captures messages in an `Inbox`. Useful for tests. |
| `disabled` | Rejects every send with an explicit error. |

Custom backends implement `EmailBackend`:

```rust
use async_trait::async_trait;
use lahak::mail::{EmailBackend, EmailError, EmailMessage, SendReceipt};

struct MyProvider;

#[async_trait]
impl EmailBackend for MyProvider {
    fn name(&self) -> &'static str {
        "my-provider"
    }

    async fn send(&self, message: &EmailMessage) -> Result<SendReceipt, EmailError> {
        // Convert the provider-neutral message into your provider's API call.
        Ok(SendReceipt::new(self.name()))
    }
}
```

The backend receives a message whose addresses, MIME headers, and
transport-managed headers have been validated. CR/LF and other control
characters are rejected in subjects and header values. This does not make
arbitrary header values, bodies, or sender overrides trustworthy: applications
must still treat user-supplied content as untrusted and should allowlist any
header names they accept from users. `send_many` has a default implementation
that loops over `send`; provider backends can override it to use a batch API.

If you already have a lettre transport, wrap it instead of reimplementing the
adapter:

```rust
use lahak::mail::LettreBackend;

let backend = LettreBackend::new("my-lettre-transport", my_transport);
```

Programmatic custom backends can be passed to the application builder:

```rust
let mailers = lahak::mail::Mailers::new(lahak::mail::Mailer::new(
    "default",
    std::sync::Arc::new(MyProvider),
    lahak::mail::EmailAddress::parse("Example <no-reply@example.com>")?,
));
let (listener, app, session_store) =
    lahak::build_application_with_mailers(&settings, &registrations, mailers).await;
```

The `run-server` CLI path builds its mailer from `[email]`. Use
`build_application_with_mailers` when you need to inject a custom backend and
serve the router yourself.

## Security notes

- The configured `from` is only a default. `EmailMessage::builder().from(...)`
  overrides both the message header and the SMTP envelope sender. Do not pass
  user input to `from`; keep a fixed, verified sender and use `reply_to` for the
  user's address.
- The mail layer does not rate-limit sends or cap recipient counts, body size,
  or header size. Applications that send to user-supplied addresses should add
  per-user or per-IP limits, cooldowns, and recipient caps.
- Use `tls = "starttls"` or `tls = "implicit"` in production. `tls = "none"`
  sends credentials and messages in clear text.
- `console`, `file`, and `memory` backends are for development and testing.
  Do not enable them in production. The console backend prints message content
  to standard output, and the file backend writes envelope details, including
  Bcc addresses.
- Error messages may include escaped representations of invalid input. Escape
  them normally if they are rendered in HTML.

## Capturing email in tests

The integration test harness configures a memory backend and exposes the
captured `Inbox`:

```rust
let message = lahak::mail::EmailMessage::builder()
    .to("user@example.com")
    .subject("Registration")
    .text("Confirm your account")
    .build()?;

ctx.mailers.default().send(message).await?;

assert_eq!(ctx.inbox.len(), 1);
assert_eq!(ctx.inbox.messages()[0].subject(), "Registration");
```

Use `Inbox::messages()`, `captured()`, `take()`, and `clear()` to inspect or
reset captured mail. Each test context has its own inbox, so parallel tests do
not share messages.

For black-box tests, configure the `file` backend with a temporary directory
and inspect the generated `.eml` and `.json` files.

## Current scope

V1 configures one default mailer. The `Mailers` registry already supports named
aliases, so multiple delivery configurations can be added later without
changing `EmailMessage` or `EmailBackend`. Provider backends such as Mailgun,
SES, and Postmark, attachments, templates, and webhook tracking are future work.
