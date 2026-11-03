use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command};

use crate::app::{AppRegistration, CliCommandRegistry, HostCliCommandHandler};
use crate::cli::args::Format;
use crate::cli::migrate::{migrate, show_migrations};
use crate::configuration::Settings;

#[derive(Clone, Copy)]
enum CoreHandler {
    DumpConfig,
    Migrate,
    ShowMigrations,
    CollectStatic,
}

/// Register Lahak's built-in CLI commands.
pub fn register(registry: &mut CliCommandRegistry) {
    registry.register(
        Command::new("dump-config")
            .about("Dump configuration to stdout")
            .arg(
                Arg::new("format")
                    .short('f')
                    .long("format")
                    .value_name("FORMAT")
                    .value_parser(clap::value_parser!(Format))
                    .default_value("toml")
                    .help("The configuration format"),
            ),
        CoreHandler::DumpConfig,
    );
    registry.register(
        Command::new("migrate").about("Apply DB migrations"),
        CoreHandler::Migrate,
    );
    registry.register(
        Command::new("show-migrations").about("Show the migrations"),
        CoreHandler::ShowMigrations,
    );
    registry.register(
        Command::new("collect-static")
            .about("Collect embedded static assets into a directory")
            .arg(
                Arg::new("dry-run")
                    .short('n')
                    .long("dry-run")
                    .action(clap::ArgAction::SetTrue)
                    .help("List the assets without writing files"),
            )
            .arg(
                Arg::new("destination")
                    .long("destination")
                    .value_name("DIR")
                    .value_parser(clap::value_parser!(PathBuf))
                    .help("Override staticfiles.output_dir from configuration"),
            ),
        CoreHandler::CollectStatic,
    );
}

#[async_trait::async_trait]
impl HostCliCommandHandler for CoreHandler {
    async fn handle_command(
        &self,
        _command_name: &str,
        matches: &ArgMatches,
        settings: &Settings,
        registrations: &[AppRegistration],
    ) {
        match self {
            Self::DumpConfig => {
                let format = matches
                    .get_one::<Format>("format")
                    .copied()
                    .unwrap_or(Format::Toml);
                crate::cli::dump_config::dump_config(settings, &format);
            }
            Self::Migrate => {
                if let Err(error) = migrate(settings, registrations).await {
                    eprintln!("Migration failed: {error}");
                    std::process::exit(1);
                }
            }
            Self::ShowMigrations => {
                if let Err(error) = show_migrations(settings, registrations).await {
                    eprintln!("Could not show migrations: {error}");
                    std::process::exit(1);
                }
            }
            Self::CollectStatic => {
                let destination = matches
                    .get_one::<PathBuf>("destination")
                    .or(settings.staticfiles.output_dir.as_ref());
                let Some(destination) = destination else {
                    eprintln!("Error: no destination configured for collect-static.");
                    eprintln!(
                        "Set [staticfiles].output_dir in the config file or pass --destination <DIR>."
                    );
                    std::process::exit(2);
                };
                let dry_run = matches.get_flag("dry-run");
                if let Err(error) =
                    crate::cli::collect_static::collect_static(registrations, destination, dry_run)
                {
                    eprintln!("Failed to collect static assets: {error}");
                    std::process::exit(1);
                }
            }
        }
    }
}
