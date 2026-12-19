use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command};

use crate::app::CliCommandRegistry;

/// Identity displayed by the shared CLI's `--help` and `--version` output.
///
/// App entry points usually get this from Cargo metadata through
/// [`crate::cli::args::Args::parse_with`] or the `lahak::run!` macro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliMetadata {
    /// Command name shown by `--version`.
    pub name: &'static str,
    /// Version shown by `--version`.
    pub version: &'static str,
    /// Optional description shown at the top of `--help`.
    pub about: Option<&'static str>,
}

impl CliMetadata {
    /// Create metadata without a description.
    pub const fn new(name: &'static str, version: &'static str) -> Self {
        Self {
            name,
            version,
            about: None,
        }
    }

    /// Attach a description. An empty description is treated as absent.
    pub const fn with_about(mut self, about: &'static str) -> Self {
        self.about = if about.is_empty() { None } else { Some(about) };
        self
    }
}

/// Parsed command-line arguments.
#[derive(Debug, Clone)]
pub struct Args {
    /// Optional explicit configuration file.
    pub config: Option<PathBuf>,
    /// Selected command name, if any.
    pub command: Option<String>,
    /// Matches for the selected command.
    pub matches: ArgMatches,
}

impl Args {
    /// Build the CLI using `lahak-core`'s own identity.
    ///
    /// Hosts that want their application name and version displayed should use
    /// [`Args::build_cli_with`].
    pub fn build_cli(registry: &CliCommandRegistry) -> Command {
        Self::build_cli_with(
            registry,
            CliMetadata::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        )
    }

    /// Build the CLI from the unified host and app command registry.
    pub fn build_cli_with(registry: &CliCommandRegistry, metadata: CliMetadata) -> Command {
        registry
            .validate()
            .expect("invalid CLI command registrations");

        let mut cmd = Command::new(metadata.name)
            .version(metadata.version)
            .arg_required_else_help(true)
            .arg(
                Arg::new("config")
                    .short('c')
                    .long("config")
                    .value_name("FILE")
                    .value_parser(clap::value_parser!(PathBuf))
                    .global(true)
                    .help("Path to configuration file"),
            );

        if let Some(about) = metadata.about {
            cmd = cmd.about(about);
        }

        for command in registry.command_definitions() {
            cmd = cmd.subcommand(command.clone());
        }

        cmd
    }

    /// Parse arguments using `lahak-core`'s own CLI identity.
    ///
    /// Hosts that want their application name and version displayed should use
    /// [`Args::parse_with`].
    pub fn parse(registry: &CliCommandRegistry) -> Self {
        Self::parse_with(
            registry,
            CliMetadata::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        )
    }

    /// Parse arguments using the unified host and app command registry.
    pub fn parse_with(registry: &CliCommandRegistry, metadata: CliMetadata) -> Self {
        let cli = Self::build_cli_with(registry, metadata);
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

    use super::{Args, CliMetadata};
    use crate::app::{AppRegistration, CliCommandRegistry, HostCliCommandHandler};

    #[test]
    fn build_cli_with_uses_host_metadata() {
        let registry = CliCommandRegistry::default();
        let cli = Args::build_cli_with(
            &registry,
            CliMetadata::new("my-site", "1.2.3").with_about("My Lahak site"),
        );

        assert_eq!(cli.get_name(), "my-site");
        assert_eq!(cli.get_version(), Some("1.2.3"));
        assert_eq!(
            cli.get_about().map(ToString::to_string).as_deref(),
            Some("My Lahak site")
        );
    }

    #[test]
    fn empty_cli_description_is_omitted() {
        let metadata = CliMetadata::new("my-site", "1.2.3").with_about("");

        assert_eq!(metadata.about, None);
    }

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
    fn config_option_is_accepted_after_a_subcommand() {
        let mut registry = CliCommandRegistry::default();
        registry.register(Command::new("show-routes"), NoopHostHandler);
        let cli = Args::build_cli(&registry);
        let matches = cli
            .try_get_matches_from(["lahak", "show-routes", "--config", "dev.toml"])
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
