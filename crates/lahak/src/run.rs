//! Application bootstrap: configuration, tracing, CLI parsing, and dispatch.

use std::path::PathBuf;

use lahak_core::app::{AppRegistration, CliCommandRegistry};
use lahak_core::cli::{Args, CliMetadata};
use lahak_core::configuration::{self, Settings};
use lahak_core::telemetry::{get_subscriber, init_subscriber};

/// Errors returned while starting or dispatching a Lahak application.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The configuration file or environment variables could not be loaded.
    #[error("configuration error: {0}")]
    Configuration(String),
    /// The async runtime could not be created.
    #[error("could not start the async runtime: {0}")]
    Runtime(#[from] std::io::Error),
    /// Registered apps failed validation.
    #[error(transparent)]
    Registration(#[from] lahak_core::app::AppRegistrationError),
    /// The requested command is not registered.
    #[error("unknown command: {0}")]
    UnknownCommand(String),
    /// No command was provided.
    #[error("no command provided; run with --help to list available commands")]
    NoCommand,
}

/// Load the configuration, build the CLI, and dispatch the selected command.
///
/// This is the one-line entry point for most applications:
///
/// ```rust,ignore
/// fn main() -> Result<(), lahak::Error> {
///     lahak::run!(my_app::register_apps)
/// }
/// ```
///
/// The `run!` macro captures the calling package's Cargo metadata so `--help`
/// and `--version` show the application's name and version. This function is
/// the equivalent without that metadata and displays Lahak's own identity.
///
/// `register_apps` receives the loaded settings so registration can depend on
/// configuration. The function creates a multi-threaded Tokio runtime; use
/// [`run_async`] when the caller already owns a runtime.
pub fn run<F>(register_apps: F) -> Result<(), Error>
where
    F: FnOnce(&Settings) -> Vec<AppRegistration>,
{
    run_with(default_cli_metadata(), register_apps)
}

/// Like [`run()`], but with explicit CLI identity metadata.
///
/// Use this when the application name or version must differ from Cargo
/// package metadata, or when the entry point is not a Cargo package.
pub fn run_with<F>(metadata: CliMetadata, register_apps: F) -> Result<(), Error>
where
    F: FnOnce(&Settings) -> Vec<AppRegistration>,
{
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(run_async_with(metadata, register_apps))
}

/// Async variant of [`run()`] for callers that already own a Tokio runtime.
pub async fn run_async<F>(register_apps: F) -> Result<(), Error>
where
    F: FnOnce(&Settings) -> Vec<AppRegistration>,
{
    run_async_with(default_cli_metadata(), register_apps).await
}

/// Async variant of [`run_with`] for callers that already own a Tokio runtime.
pub async fn run_async_with<F>(metadata: CliMetadata, register_apps: F) -> Result<(), Error>
where
    F: FnOnce(&Settings) -> Vec<AppRegistration>,
{
    let config_path = config_path_from_args();
    let settings = configuration::get_configuration(&config_path)
        .map_err(|error| Error::Configuration(error.to_string()))?;

    let registrations = register_apps(&settings);

    // `check` must be able to report invalid registrations instead of failing
    // while app commands are registered. It does not need app subcommands, only
    // the registrations themselves for app-contributed checks.
    let checking = command_requested("check");

    let mut commands = CliCommandRegistry::default();
    if !checking {
        commands.register_apps(&registrations)?;
    }
    lahak_core::cli::commands::register(&mut commands);
    crate::server::register_cli_commands(&mut commands);

    let args = Args::parse_with(&commands, metadata);

    // The check command must be able to report invalid production settings
    // rather than failing before it can run. Other commands validate first.
    if args.command.as_deref() != Some("check") {
        settings.validate().map_err(Error::Configuration)?;
    }

    // Keep the default at `info`; `RUST_LOG` can still raise or lower it.
    init_subscriber(get_subscriber("info".to_owned()));

    match args.command.as_deref() {
        Some(command_name) => {
            let dispatched = commands
                .dispatch(
                    command_name,
                    args.get_subcommand_matches(),
                    &settings,
                    &registrations,
                )
                .await;
            if !dispatched {
                return Err(Error::UnknownCommand(command_name.to_owned()));
            }
        }
        None => return Err(Error::NoCommand),
    }

    Ok(())
}

/// CLI identity used when the caller does not supply application metadata.
fn default_cli_metadata() -> CliMetadata {
    CliMetadata::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
        .with_about(env!("CARGO_PKG_DESCRIPTION"))
}

/// Return whether the first non-option argument is the named command.
fn command_requested(name: &str) -> bool {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-c" || arg == "--config" {
            args.next();
            continue;
        }
        if arg.starts_with("--config=") {
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        return arg == name;
    }
    false
}

/// Read `-c FILE`, `--config FILE`, or `--config=FILE` from the process
/// arguments before the CLI is built.
fn config_path_from_args() -> Option<PathBuf> {
    config_path_from_iter(std::env::args().skip(1))
}

fn config_path_from_iter<I>(args: I) -> Option<PathBuf>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        if arg == "--" {
            return None;
        }
        if arg == "-c" || arg == "--config" {
            return args.next().map(PathBuf::from);
        }
        if let Some(value) = arg.strip_prefix("--config=") {
            return Some(PathBuf::from(value));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::config_path_from_iter;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn config_path_accepts_short_and_long_flags() {
        assert_eq!(
            config_path_from_iter(args(&["run-server", "-c", "dev.toml"])),
            Some(PathBuf::from("dev.toml"))
        );
        assert_eq!(
            config_path_from_iter(args(&["--config", "dev.toml"])),
            Some(PathBuf::from("dev.toml"))
        );
        assert_eq!(
            config_path_from_iter(args(&["--config=dev.toml"])),
            Some(PathBuf::from("dev.toml"))
        );
    }

    #[test]
    fn config_path_is_absent_without_flags() {
        assert_eq!(config_path_from_iter(args(&["run-server"])), None);
        assert_eq!(config_path_from_iter(args(&["-c"])), None);
    }

    #[test]
    fn config_path_ignores_arguments_after_the_separator() {
        assert_eq!(
            config_path_from_iter(args(&["dbshell", "--", "-c", "select 1"])),
            None
        );
    }
}
