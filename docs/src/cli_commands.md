# CLI Commands Architecture

This document explains how the app-based CLI command system works in Lahak.

## Overview

The CLI command system allows each app to provide its own commands, which are integrated into the main CLI during startup. Each app owns its routes, permissions, and CLI registration.

## How It Works

### 1. App Registration

Each app exposes a `register` function returning an `AppRegistration` from
`lahak_core::app`. Give the app a stable, unique ID and specify its route root:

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

1. **App Registration**: `server::register_apps` calls each app's `register` function
2. **Command Collection**: Startup collects commands from the returned `AppRegistration` values
3. **CLI Building**: The CLI is built using `Args::build_cli(registrations)`, including core and app commands
4. **Command Parsing**: Arguments are parsed against the complete command set
5. **Command Routing**: When a command is executed, the matching app handler is called

## Creating a CLI Command for Your App

### Step 1: Create a CLI Module

Create a new file in your app's directory (e.g., `src/auth/cli.rs`):

```rust
use clap::{ArgMatches, Command};
use lahak_core::app::CliCommandHandler;
use lahak_core::configuration::Settings;

pub struct AuthCliHandler;

#[async_trait::async_trait]
impl CliCommandHandler for AuthCliHandler {
    async fn handle_command(&self, command_name: &str, matches: &ArgMatches, settings: &Settings) {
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
use lahak_core::app::AppRegistration;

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
cargo run -- --help

# See your command's help
cargo run -- create-user --help

# Run your command
cargo run -- create-user --username john --email john@example.com
```

## Core vs App Commands

### Core Commands

Core commands (defined in `crates/lahak-core/src/cli/args.rs`) include:
- `run-server`: Start the HTTP server
- `dump-config`: Display configuration
- `migrate`: Run database migrations
- `show-migrations`: Display migration status
- `collect-static`: Export embedded static files to a directory

These are system-level commands that don't belong to any specific app.

`migrate` collects migration sets from registered apps, validates their
dependencies, and applies pending migrations in topological order.
`show-migrations` lists each app-scoped migration ID and its state. See
[App Migrations](app_registration.md#migrations) for defining app migrations and
cross-app dependencies.

### Collecting Static Assets

`collect-static` writes shared and registered app assets to a directory while
preserving their URL paths. The destination is optional; configure a default
with:

```toml
[staticfiles]
output_dir = "staticfiles"
```

If neither this setting nor `--destination` is provided, the command explains
how to set one and exits without writing files. `--destination` overrides the
configured path for one invocation. Use `-n` / `--dry-run` to list the planned
files without writing anything:

```bash
cargo run -- collect-static --dry-run
cargo run -- collect-static --destination /srv/www
```

The output includes paths such as `css/main.min.css` and
`static/auth-admin/css/admin.min.css`, which mirror the paths requested by the
browser. Compressed `.gz` sidecars are exported too, so a front-end HTTP server
such as nginx can serve them when the client accepts gzip. Existing destination
files that are not part of the current asset set are left untouched.

### App Commands

App commands are provided by individual apps and typically relate to that app's domain:
- `create-user` (from the auth app): User management
- Future examples: `send-email` (from EmailApp), `generate-report` (from ReportsApp), etc.

## Benefits

1. **Modularity**: Each app owns its CLI commands
2. **Discoverability**: Commands are automatically available when the app is registered
3. **Consistency**: Same pattern as routes and admin modules
4. **Type Safety**: Full use of Clap's type-safe argument parsing
5. **Maintainability**: CLI code lives with the app that implements the functionality

## Architecture Diagram

```
main.rs
  ├─→ Call each app's register function
  │     ├─→ auth::register → provides create-user command
  │     ├─→ homepage_and_health::register → no commands
   │     └─→ lahak-auth-admin::register → no commands
  │
  ├─→ Build CLI dynamically
  │     ├─→ Core commands (run-server, migrate, etc.)
  │     └─→ App commands (create-user, etc.)
  │
  ├─→ Parse arguments
  │
  └─→ Route to handler
        ├─→ Core commands → handled in main.rs
        └─→ App commands → routed to app's CliCommandHandler
```

## Advanced Usage

### Accessing Database Connection

Commands can access the database through the `Settings`:

```rust
use lahak_core::db::{get_db_conn, ConnOpts::WithDB};

async fn handle_command(&self, command_name: &str, matches: &ArgMatches, settings: &Settings) {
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

Since CLI handlers can access the same models and services as your web routes, you can share business logic:

```rust
// In your app's models or services
impl User {
    pub async fn create_from_form(conn: &PgPool, form: &NewUserForm) -> Result<User, Error> {
        // Shared logic used by both CLI and web routes
    }
}

// Used in CLI
let user = User::create_from_form(&conn, &form).await?;

// Also used in web route handler
let user = User::create_from_form(&state.db_pool, &form).await?;
```

## Migration Guide

If you have existing CLI commands in `crates/lahak-core/src/cli/` that should
belong to an app:

1. Create a `cli.rs` module in the app's directory
2. Move the command implementation to the new module
3. Implement `CliCommandHandler` for the app
4. Register them with `.with_cli(commands, handler)` on the app's
   `AppRegistration`
5. Remove the old command from `crates/lahak-core/src/cli/args.rs`
6. Remove any imports in `src/main.rs`

The `create-user` command migration is a good reference example.
