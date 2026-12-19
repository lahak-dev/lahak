/// CLI argument parsing and host metadata.
pub mod args;
/// The `collect-static` command.
pub mod collect_static;
/// Built-in command definitions and registration.
pub mod commands;
/// The `dbshell` command.
pub mod dbshell;
/// The `dump-config` command.
pub mod dump_config;
/// The `migrate` command.
pub mod migrate;
/// The `run-server` command.
pub mod run_server;

pub use args::{Args, CliMetadata};
