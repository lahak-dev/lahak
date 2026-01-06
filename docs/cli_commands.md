# CLI Commands Architecture

This document explains how the app-based CLI command system works in Lahak.

## Overview

The CLI command system allows each registered app to provide its own commands, which are automatically integrated into the main CLI. This follows the same pattern as apps providing routes, permissions, and admin modules.

## How It Works

### 1. App Trait Extension

The `App` trait in `src/core/app.rs` has been extended with two new methods:

```rust
fn get_cli_commands(&self) -> Vec<Command> {
    vec![]
}

fn get_cli_handler(&self) -> Option<Box<dyn CliCommandHandler>> {
    None
}
```

### 2. CLI Command Handler Trait

Apps that want to provide CLI commands must implement the `CliCommandHandler` trait:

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

1. **App Registration**: In `main.rs`, all apps are registered with the `AppRegistry` before CLI parsing
2. **Command Collection**: The registry collects all commands from registered apps via `get_cli_commands()`
3. **Dynamic CLI Building**: The CLI is built dynamically using `Args::build_cli(registry)` which includes both core commands and app commands
4. **Command Parsing**: Arguments are parsed against the complete command set
5. **Command Routing**: When a command is executed, the registry routes it to the appropriate app's CLI handler

## Creating a CLI Command for Your App

### Step 1: Create a CLI Module

Create a new file in your app's directory (e.g., `src/auth/cli.rs`):

```rust
use clap::{ArgMatches, Command};
use crate::core::app::CliCommandHandler;
use crate::core::configuration::Settings;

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

### Step 2: Expose the CLI Module

In your app's `mod.rs`, add the CLI module:

```rust
mod cli;

use crate::core::app::App;

pub struct AuthApp {}

impl App for AuthApp {
    // ... other methods ...

    fn get_cli_commands(&self) -> Vec<clap::Command> {
        cli::get_auth_commands()
    }

    fn get_cli_handler(&self) -> Option<Box<dyn crate::core::app::CliCommandHandler>> {
        Some(Box::new(cli::AuthCliHandler))
    }
}
```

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

Core commands (defined in `src/cli/args.rs`) include:
- `run-server`: Start the HTTP server
- `dump-config`: Display configuration
- `migrate`: Run database migrations
- `show-migrations`: Display migration status

These are system-level commands that don't belong to any specific app.

### App Commands

App commands are provided by individual apps and typically relate to that app's domain:
- `create-user` (from AuthApp): User management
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
  ├─→ Register apps (AppRegistry)
  │     ├─→ AuthApp → provides create-user command
  │     ├─→ HomeApp → no commands
  │     └─→ AdminApp → no commands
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
use crate::core::db::{get_db_conn, ConnOpts::WithDB};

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
        Command::new("list-users").about("List all users")...,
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

If you have existing CLI commands in the core `src/cli/` directory that should belong to an app:

1. Create a `cli.rs` module in the app's directory
2. Move the command implementation to the new module
3. Implement `CliCommandHandler` for the app
4. Add `get_cli_commands()` and `get_cli_handler()` to the app's `App` impl
5. Remove the old command from `src/cli/args.rs` Commands enum
6. Remove any imports in `src/main.rs`

The `create-user` command migration is a good reference example.