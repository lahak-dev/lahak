use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command};

use crate::app::CliCommandRegistry;

#[derive(Debug, Clone)]
pub struct Args {
    pub config: Option<PathBuf>,
    pub command: Option<String>,
    pub matches: ArgMatches,
}

impl Args {
    /// Build the CLI from the unified host and app command registry.
    pub fn build_cli(registry: &CliCommandRegistry) -> Command {
        registry
            .validate()
            .expect("invalid CLI command registrations");

        let mut cmd = clap::command!().arg_required_else_help(true).arg(
            Arg::new("config")
                .short('c')
                .long("config")
                .value_name("FILE")
                .value_parser(clap::value_parser!(PathBuf))
                .help("Path to configuration file"),
        );

        for command in registry.command_definitions() {
            cmd = cmd.subcommand(command.clone());
        }

        cmd
    }

    /// Parse arguments using the unified host and app command registry.
    pub fn parse(registry: &CliCommandRegistry) -> Self {
        let cli = Self::build_cli(registry);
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use clap::{Arg, ArgMatches, Command};

    use super::Args;
    use crate::app::{AppRegistration, CliCommandRegistry, HostCliCommandHandler};

    #[test]
    fn config_option_parses_as_a_path() {
        let mut registry = CliCommandRegistry::default();
        registry.register(Command::new("dump-config"), NoopHostHandler);
        let cli = Args::build_cli(&registry);
        let matches = cli
            .try_get_matches_from(["lahak", "-c", "dev.toml", "dump-config"])
            .unwrap();
        assert_eq!(
            matches.get_one::<PathBuf>("config"),
            Some(&PathBuf::from("dev.toml"))
        );
    }

    #[test]
    fn collect_static_accepts_dry_run_and_destination_options() {
        let command = Command::new("collect-static")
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
            );
        let mut registry = CliCommandRegistry::default();
        registry.register(command, NoopHostHandler);
        let matches = Args::build_cli(&registry)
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
    #[should_panic(expected = "invalid CLI command registrations")]
    fn app_commands_cannot_shadow_core_commands() {
        let app = AppRegistration::new("app", "", axum::Router::new())
            .with_cli(vec![Command::new("collect-static")], NoopHandler);
        let mut registry = CliCommandRegistry::default();
        registry.register_apps(&[app]).unwrap();
        registry.register(Command::new("collect-static"), NoopHostHandler);
        Args::build_cli(&registry);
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

    struct NoopHostHandler;

    #[async_trait::async_trait]
    impl HostCliCommandHandler for NoopHostHandler {
        async fn handle_command(
            &self,
            _command_name: &str,
            _matches: &ArgMatches,
            _settings: &crate::configuration::Settings,
            _registrations: &[AppRegistration],
        ) {
        }
    }
}
