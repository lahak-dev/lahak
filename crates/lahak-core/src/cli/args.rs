use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command, ValueEnum};

use crate::app::{AppRegistration, AppRegistrationError};

#[derive(Debug, Clone)]
pub struct Args {
    pub config: Option<PathBuf>,
    pub command: Option<String>,
    pub matches: ArgMatches,
}

impl Args {
    /// Build the CLI with host-provided core commands and app-provided commands.
    pub fn build_cli(registrations: &[AppRegistration], core_commands: &[Command]) -> Command {
        crate::app::validate_registrations(registrations).expect("invalid app registrations");
        validate_reserved_commands(registrations, core_commands)
            .expect("invalid app CLI command registrations");

        let mut cmd = clap::command!().arg_required_else_help(true).arg(
            Arg::new("config")
                .short('c')
                .long("config")
                .value_name("FILE")
                .help("Path to configuration file"),
        );

        for core_command in core_commands {
            cmd = cmd.subcommand(core_command.clone());
        }

        // Add commands from registered apps
        for app_cmd in crate::app::get_cli_commands(registrations) {
            cmd = cmd.subcommand(app_cmd);
        }

        cmd
    }

    /// Parse arguments from the command line using the registered apps
    pub fn parse(registrations: &[AppRegistration], core_commands: &[Command]) -> Self {
        let cli = Self::build_cli(registrations, core_commands);
        let matches = cli.get_matches();

        let config = matches.get_one::<PathBuf>("config").cloned();
        let (command, subcommand_matches) = matches.subcommand().unwrap_or(("", &matches));

        Args {
            config,
            command: (!command.is_empty()).then(|| command.to_owned()),
            matches: subcommand_matches.clone(),
        }
    }

    /// Get the subcommand matches
    pub fn get_subcommand_matches(&self) -> &ArgMatches {
        &self.matches
    }
}

fn validate_reserved_commands(
    registrations: &[AppRegistration],
    core_commands: &[Command],
) -> Result<(), AppRegistrationError> {
    for app in registrations {
        for command in &app.cli_commands {
            if core_commands
                .iter()
                .any(|core| core.get_name() == command.get_name())
            {
                return Err(AppRegistrationError::ReservedCliCommand {
                    app: app.id().to_owned(),
                    command: command.get_name().to_owned(),
                });
            }
        }
    }

    Ok(())
}

#[derive(ValueEnum, Copy, Clone, Debug, PartialEq, Eq)]
pub enum Format {
    Toml,
    Yaml,
}

impl std::fmt::Display for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_possible_value()
            .expect("no values are skipped")
            .get_name()
            .fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use clap::{Arg, ArgMatches, Command};

    use super::Args;
    use crate::app::AppRegistration;

    #[test]
    fn collect_static_accepts_dry_run_and_destination_options() {
        let core_commands = [Command::new("collect-static")
            .arg(
                Arg::new("dry-run")
                    .short('n')
                    .long("dry-run")
                    .action(clap::ArgAction::SetTrue),
            )
            .arg(
                Arg::new("destination")
                    .long("destination")
                    .value_parser(clap::value_parser!(PathBuf)),
            )];
        let matches = Args::build_cli(&[], &core_commands)
            .try_get_matches_from([
                "lahak",
                "collect-static",
                "-n",
                "--destination",
                "public-assets",
            ])
            .unwrap();
        let (_, matches) = matches.subcommand().unwrap();

        assert!(matches.get_flag("dry-run"));
        assert_eq!(
            matches.get_one::<PathBuf>("destination"),
            Some(&PathBuf::from("public-assets"))
        );
    }

    #[test]
    #[should_panic(expected = "invalid app CLI command registrations")]
    fn app_commands_cannot_shadow_core_commands() {
        let app = AppRegistration::new("app", "", axum::Router::new())
            .with_cli(vec![Command::new("collect-static")], NoopHandler);
        Args::build_cli(&[app], &[Command::new("collect-static")]);
    }

    struct NoopHandler;

    #[async_trait::async_trait]
    impl crate::app::CliCommandHandler for NoopHandler {
        async fn handle_command(
            &self,
            _command_name: &str,
            _matches: &ArgMatches,
            _settings: &crate::configuration::Settings,
        ) {
        }
    }
}
