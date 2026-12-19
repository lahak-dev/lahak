# CLI Commands Architecture

This document explains how app, core, and host CLI commands are registered and
dispatched in Lahak.

## Overview

The CLI command system lets each app provide commands integrated into the main
CLI at startup. Each app owns its routes, permissions, and CLI registration.

## How It Works

### 1. App Registration

Each app exposes a `register` function returning an `AppRegistration` from
`lahak::core::app`. Give the app a stable, unique ID and specify its route root:

```rust
pub fn register() -> AppRegistration {
    AppRegistration::new("auth", "/auth", routes)
        .with_model_permissions(["user"])
        .with_additional_permissions(["user.export"])
        .without_permissions(["user.delete"])
        .with_cli(get_auth_commands(), AuthCliHandler)
}
```

### 2. CLI Command Handler Trait

Apps that want to provide CLI commands implement `CliCommandHandler` and attach
it with `.with_cli(...)`:

```rust
#[async_trait::async_trait]
pub trait CliCommandHandler: Send + Sync {
    async fn handle_command(
        &self,
        command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
    );
}
```

### 3. Command Registration Flow

1. **App Registration**: `lahak::run!` calls the host's `register_apps` function,
   which calls each app's `register` function.
2. **Command Registration**: `lahak-core` registers built-in commands, `lahak`
   registers `run-server`, and app commands come from `AppRegistration`.
3. **CLI Building**: `Args::build_cli_with` builds Clap from the shared
   `CliCommandRegistry` and validates command-name conflicts.
4. **Command Parsing and Dispatch**: `Args::parse_with` parses the command, and
   `CliCommandRegistry` routes it to its registered handler.

`lahak::run!` uses the calling package's Cargo name, version, and description
for `--help` and `--version`. Applications using the plain `lahak::run`
function get Lahak's own CLI identity; use `lahak::run_with` when you need
explicit metadata.

A custom host that builds its own registry can register the same commands:

```rust,ignore
use lahak::core::app::CliCommandRegistry;
use lahak::core::cli::{Args, CliMetadata};

let mut cli = CliCommandRegistry::default();
cli.register_apps(&registrations)?;
lahak::core::cli::commands::register(&mut cli);
lahak::server::register_cli_commands(&mut cli);

let args = Args::parse_with(
    &cli,
    CliMetadata::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
);
```

`AppRegistration::with_cli(...)` remains the app-facing API; apps do not need to
interact with the registry directly.

## Creating a CLI Command for Your App

### Step 1: Create a CLI Module

Create a new file in your app's directory (e.g., `src/auth/cli.rs`):

```rust
use clap::{ArgMatches, Command};
use lahak::core::app::CliCommandHandler;
use lahak::core::configuration::Settings;

pub struct AuthCliHandler;

#[async_trait::async_trait]
impl CliCommandHandler for AuthCliHandler {
    async fn handle_command(
        &self,
        command_name: &str,
        matches: &ArgMatches,
        settings: &Settings,
    ) {
        match command_name {
            "create-user" => {
                let username = matches.get_one::<String>("username").unwrap();
                let email = matches.get_one::<String>("email").unwrap();
                // ... handle command
            }
            _ => {
                eprintln!("Unknown command: {}", command_name);
            }
        }
    }
}

pub fn get_auth_commands() -> Vec<Command> {
    vec![
        Command::new("create-user")
            .about("Create a new user")
            .arg(
                clap::Arg::new("username")
                    .short('u')
                    .long("username")
                    .required(true)
                    .help("Username for the new user"),
            )
            .arg(
                clap::Arg::new("email")
                    .short('e')
                    .long("email")
                    .required(true)
                    .help("Email address for the new user"),
            )
    ]
}
```

### Step 2: Register the CLI From the App

In your app's `mod.rs`, add the CLI module:

```rust
use lahak::core::app::AppRegistration;

mod cli;

pub fn register() -> AppRegistration {
    AppRegistration::new("auth", "/auth", routes)
        .with_cli(cli::get_auth_commands(), cli::AuthCliHandler)
}
```

App IDs must be unique and contain only ASCII letters, digits, hyphens, and
underscores. CLI command names must be unique across apps and cannot shadow
built-in commands such as `migrate` or `run-server`. See
[App Registration](app_registration.md) for the complete registration contract.

### Step 3: Test Your Command

Your command is now automatically available:

```bash
# See all commands
cargo run -p lahak-demo -- --help

# See your command's help
cargo run -p lahak-demo -- create-user --help

# Run your command
cargo run -p lahak-demo -- create-user --username john --email john@example.com
```

## Core vs App Commands

### Core Commands

Core commands (registered in `lahak-core/src/cli/commands.rs`) include:
- `dbshell`: Open a PostgreSQL shell using the configured connection settings
- `dump-config`: Display configuration
- `migrate`: Run database migrations
- `show-migrations`: Display migration status
- `collect-static`: Export embedded static files to a directory

These are framework-level commands that don't belong to any specific app.
`lahak` registers `run-server`, `show-routes`, and `check` alongside them because
the default server assembly and deployment checks live in that crate.
Applications that build a custom server can register their own `run-server`
instead.

`check` runs project configuration and deployment checks. Use
`lahak check --deploy` in staging and `lahak check --database` for database and
pending-migration checks. Use `run-server --strict` for a deployment that must
fail on security warnings, and `run-server --skip-checks` only when checks are
performed separately. See [Project checks](checks.md).

`migrate` collects migration sets from registered apps, validates their
dependencies, and applies pending migrations in topological order.
`show-migrations` lists each app-scoped migration ID and its state. See
[App Migrations](app_registration.md#migrations) for defining app migrations and
cross-app dependencies.

### Opening a database shell

`dbshell` launches `psql` with the host, port, user, and database from the
`[database]` configuration (or `LAHAK_DATABASE__*` environment overrides). The
configured password is passed through `PGPASSWORD` rather than the command line,
and `PGSSLMODE` follows the configured TLS settings. The PostgreSQL client tools
must be installed and `psql` available on `PATH`.

```bash
cargo run -p lahak-demo -- dbshell
cargo run -p lahak-demo -- dbshell -- -c '\dt'
```

Arguments after `--` are passed through to `psql`, and the command exits with
`psql`'s status code.

### Collecting Static Assets

`collect-static` writes shared and registered app assets to a directory while
preserving their URL paths. The destination is optional; configure a default
with (see [Configuration](configuration.md#staticfiles) for the full settings
reference):

```toml
[staticfiles]
output_dir = "staticfiles"
```

If neither this setting nor `--destination` is provided, the command explains
how to set one and exits without writing files. `--destination` overrides the
configured path for one invocation. Use `-n` / `--dry-run` to list the planned
files without writing anything:

```bash
cargo run -p lahak-demo -- collect-static --dry-run
cargo run -p lahak-demo -- collect-static --destination /srv/www
```

The output includes paths such as `css/main.min.css` and
`static/admin/css/admin.min.css`, which mirror the paths requested by the
browser. Compressed `.gz` sidecars are exported too, so a front-end HTTP server
such as nginx can serve them when the client accepts gzip. Existing destination
files that are not part of the current asset set are left untouched.

### Listing routes

`show-routes` prints every route Lahak can introspect, including both named and
unnamed routes. It does not connect to the database:

```bash
cargo run -p lahak-demo -- show-routes
```

The output is a table of route names and full URL patterns. Unnamed routes use
`-` in the name column:

```text
NAME                        PATH
homepage:index              /
-                           /current-language
auth:login                  /auth/login
i18n:set_language           /i18n/language
admin:index                 /admin

5 routes (3 named, 2 unnamed)
```

Routes declared through [`AppRouter`](urls.md#declaring-named-routes) are
recorded automatically. If you use a plain `Router`, add unnamed paths to the
manifest with `RouteManifest::unnamed("/health")`; Axum does not expose the
routes inside an opaque router, so paths added with `Router::route(...)` or
`merge_unnamed(...)` cannot be discovered. Named routes attached with
`.with_url_routes(...)` are always listed.

### App Commands

App commands are provided by individual apps and typically relate to that
app's domain:
- `create-user` (from the auth app): User management
- Future examples: `send-email` (from EmailApp), `generate-report` (from
  ReportsApp), etc.

## Benefits

1. **Modularity**: Each app owns its CLI commands
2. **Discoverability**: Commands are automatically available when the app is
   registered.
3. **Consistency**: Same pattern as routes and admin modules
4. **Type Safety**: Full use of Clap's type-safe argument parsing
5. **Maintainability**: CLI code lives with the app that implements the
   functionality.

## Architecture Diagram

```
main.rs
  ├─→ lahak::run!(register_apps)
  │     ├─→ Load configuration and initialize tracing
  │     ├─→ Call the host's register_apps
  │     │     ├─→ auth::register → auth routes, CLI commands, and admin modules
  │     │     └─→ homepage_and_health::register → no commands
  │     │
  │     ├─→ Populate CliCommandRegistry
  │     │     ├─→ Core commands → lahak-core
  │     │     ├─→ run-server → lahak
  │     │     └─→ App commands → AppRegistration
  │     │
  │     ├─→ Build CLI and parse arguments from the registry
  │     │
  │     └─→ Dispatch through the registered command handler
```

## Advanced Usage

### Accessing Database Connection

Commands can access the database through the `Settings`:

```rust
use lahak::core::db::{get_db_conn, ConnOpts::WithDB};

async fn handle_command(
    &self,
    command_name: &str,
    matches: &ArgMatches,
    settings: &Settings,
) {
    let conn = get_db_conn(&settings.database, WithDB).await;
    // Use conn for database operations
}
```

### Multiple Commands Per App

An app can provide multiple commands:

```rust
pub fn get_auth_commands() -> Vec<Command> {
    vec![
        Command::new("create-user").about("Create a new user")...,
        Command::new("delete-user").about("Delete a user")...,
    ]
}
```

### Sharing Code Between CLI and Web

CLI handlers can access the same models and services as web routes, so you can
share business logic:

```rust
// In your app's models or services
impl User {
    pub async fn create_from_form(
        conn: &PgPool,
        form: &NewUserForm,
    ) -> Result<User, Error> {
        // Shared logic used by both CLI and web routes
    }
}

// Used in CLI
let user = User::create_from_form(&conn, &form).await?;

// Also used in web route handler
let user = User::create_from_form(&state.db_pool, &form).await?;
```
