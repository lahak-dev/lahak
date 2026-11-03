use std::path::PathBuf;

use clap::{Arg, ArgMatches, Command};
use lahak::core::app::AppRegistration;
use lahak::core::cli::args::{Args, Format};
use lahak::core::cli::migrate::{migrate, show_migrations};
use lahak::core::configuration::Settings;
use lahak::server::get_listener_and_application;

#[derive(Clone, Copy)]
enum CoreHandler {
    DumpConfig,
    RunServer,
    Migrate,
    ShowMigrations,
    CollectStatic,
}

pub struct CommandSpec {
    command: Command,
    handler: CoreHandler,
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            command: Command::new("dump-config")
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
            handler: CoreHandler::DumpConfig,
        },
        CommandSpec {
            command: Command::new("run-server").about("Run the http server"),
            handler: CoreHandler::RunServer,
        },
        CommandSpec {
            command: Command::new("migrate").about("Apply DB migrations"),
            handler: CoreHandler::Migrate,
        },
        CommandSpec {
            command: Command::new("show-migrations").about("Show the migrations"),
            handler: CoreHandler::ShowMigrations,
        },
        CommandSpec {
            command: Command::new("collect-static")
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
            handler: CoreHandler::CollectStatic,
        },
    ]
}

pub fn clap_commands(commands: &[CommandSpec]) -> Vec<Command> {
    commands.iter().map(|spec| spec.command.clone()).collect()
}

pub async fn dispatch(
    commands: &[CommandSpec],
    args: &Args,
    settings: &Settings,
    registrations: &[AppRegistration],
) {
    match args.command.as_deref() {
        Some(command_name) => {
            if let Some(spec) = commands
                .iter()
                .find(|spec| spec.command.get_name() == command_name)
            {
                dispatch_core(
                    spec.handler,
                    args.get_subcommand_matches(),
                    settings,
                    registrations,
                )
                .await;
                return;
            }

            let handled = lahak::core::app::handle_cli_command(
                command_name,
                args.get_subcommand_matches(),
                settings,
                registrations,
            )
            .await;

            if !handled {
                eprintln!("Unknown command: {command_name}");
                std::process::exit(1);
            }
        }
        None => {
            // This shouldn't happen due to arg_required_else_help, but just in case.
            eprintln!("No command provided");
            std::process::exit(1);
        }
    }
}

async fn dispatch_core(
    handler: CoreHandler,
    matches: &ArgMatches,
    settings: &Settings,
    registrations: &[AppRegistration],
) {
    match handler {
        CoreHandler::DumpConfig => {
            let format = matches
                .get_one::<Format>("format")
                .copied()
                .unwrap_or(Format::Toml);
            lahak::core::cli::dump_config::dump_config(settings, &format);
        }
        CoreHandler::RunServer => {
            let (listener, app, session_store) = get_listener_and_application(settings).await;
            lahak::core::cli::run_server::run_server(settings, listener, app, session_store).await;
        }
        CoreHandler::Migrate => {
            if let Err(error) = migrate(settings, registrations).await {
                eprintln!("Migration failed: {error}");
                std::process::exit(1);
            }
        }
        CoreHandler::ShowMigrations => {
            if let Err(error) = show_migrations(settings, registrations).await {
                eprintln!("Could not show migrations: {error}");
                std::process::exit(1);
            }
        }
        CoreHandler::CollectStatic => {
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
            if let Err(error) = lahak::core::cli::collect_static::collect_static(
                registrations,
                destination,
                dry_run,
            ) {
                eprintln!("Failed to collect static assets: {error}");
                std::process::exit(1);
            }
        }
    }
}
