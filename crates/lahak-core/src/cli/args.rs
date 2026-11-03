use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command, ValueEnum};

use crate::app::AppRegistration;

#[derive(Debug, Clone)]
pub struct Args {
    pub config: Option<PathBuf>,
    pub command: Option<String>,
    pub matches: ArgMatches,
}

impl Args {
    /// Build the CLI with core commands and app-provided commands
    pub fn build_cli(registrations: &[AppRegistration]) -> Command {
        crate::app::validate_registrations(registrations).expect("invalid app registrations");

        let mut cmd = clap::command!()
            .arg_required_else_help(true)
            .arg(
                Arg::new("config")
                    .short('c')
                    .long("config")
                    .value_name("FILE")
                    .help("Path to configuration file"),
            )
            .subcommand(Command::new("run-server").about("Run the http server"))
            .subcommand(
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
            )
            .subcommand(Command::new("migrate").about("Apply DB migrations"))
            .subcommand(Command::new("show-migrations").about("Show the migrations"));

        // Add commands from registered apps
        for app_cmd in crate::app::get_cli_commands(registrations) {
            cmd = cmd.subcommand(app_cmd);
        }

        cmd
    }

    /// Parse arguments from the command line using the registered apps
    pub fn parse(registrations: &[AppRegistration]) -> Self {
        let cli = Self::build_cli(registrations);
        let matches = cli.get_matches();

        let config = matches.get_one::<PathBuf>("config").cloned();
        let (command, subcommand_matches) = matches.subcommand().unwrap_or(("", &matches));

        Args {
            config,
            command: if command.is_empty() {
                None
            } else {
                Some(command.to_string())
            },
            matches: subcommand_matches.clone(),
        }
    }

    /// Get the subcommand matches
    pub fn get_subcommand_matches(&self) -> &ArgMatches {
        &self.matches
    }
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
