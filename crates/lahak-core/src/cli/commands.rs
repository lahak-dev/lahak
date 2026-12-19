use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command};

use crate::app::{AppRegistration, CliCommandRegistry, HostCliCommandHandler};
use crate::cli::dbshell;
use crate::cli::migrate::{migrate, show_migrations};
use crate::configuration::Settings;

#[derive(Clone, Copy)]
enum CoreHandler {
    Dbshell,
    DumpConfig,
    Migrate,
    ShowMigrations,
    CollectStatic,
}

/// Register Lahak's built-in CLI commands.
pub fn register(registry: &mut CliCommandRegistry) {
    registry.register(
        Command::new("dbshell")
            .about("Open a PostgreSQL shell using the configured connection settings")
            .arg(
                Arg::new("args")
                    .value_name("ARGS")
                    .num_args(0..)
                    .last(true)
                    .allow_hyphen_values(true)
                    .help("Extra arguments passed to psql (place them after `--`)"),
            ),
        CoreHandler::Dbshell,
    );
    registry.register(
        Command::new("dump-config").about("Dump configuration to stdout"),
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
            Self::Dbshell => {
                let extra_args: Vec<String> = matches
                    .get_many::<String>("args")
                    .map(|values| values.cloned().collect())
                    .unwrap_or_default();
                match dbshell::run(&settings.database, &extra_args).await {
                    Ok(status) if status.success() => {}
                    Ok(status) => std::process::exit(status.code().unwrap_or(1)),
                    Err(error) => {
                        eprintln!("Could not open database shell: {error}");
                        eprintln!(
                            "Install the PostgreSQL client tools and make sure `psql` is on your PATH."
                        );
                        std::process::exit(1);
                    }
                }
            }
            Self::DumpConfig => crate::cli::dump_config::dump_config(settings),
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

#[cfg(test)]
mod tests {
    use super::register;
    use crate::app::CliCommandRegistry;

    #[test]
    fn dbshell_accepts_extra_arguments_after_separator() {
        let mut registry = CliCommandRegistry::default();
        register(&mut registry);
        let command = registry
            .command_definitions()
            .find(|command| command.get_name() == "dbshell")
            .expect("dbshell is registered")
            .clone();
        let matches = command
            .try_get_matches_from(["dbshell", "--", "-c", "\\dt"])
            .unwrap();
        let args: Vec<_> = matches
            .get_many::<String>("args")
            .expect("extra arguments are captured")
            .map(String::as_str)
            .collect();

        assert_eq!(args, ["-c", "\\dt"]);
    }
}
