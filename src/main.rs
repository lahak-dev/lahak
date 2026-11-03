use lahak::core::cli;
use lahak::core::cli::args::{Args, Format};
use lahak::core::cli::migrate::{migrate, show_migrations};
use lahak::core::configuration;
use lahak::core::telemetry::{get_subscriber, init_subscriber};
use lahak::server::{get_listener_and_application, register_apps};

#[tokio::main]
async fn main() {
    // We need a minimal configuration to register apps
    // First try to get config path from args if provided, otherwise use default
    let config_path = std::env::args()
        .skip(1)
        .position(|arg| arg == "-c" || arg == "--config")
        .and_then(|pos| std::env::args().nth(pos + 2))
        .map(std::path::PathBuf::from);

    let configuration =
        configuration::get_configuration(&config_path).expect("Error getting configuration");

    let registrations = register_apps(&configuration);

    // Now parse args with all app commands available
    let args = Args::parse(&registrations);

    let subscriber = get_subscriber("info".into());
    init_subscriber(subscriber);

    match args.command.as_deref() {
        Some("dump-config") => {
            let format = args
                .get_subcommand_matches()
                .get_one::<Format>("format")
                .copied()
                .unwrap_or(Format::Toml);
            cli::dump_config::dump_config(&configuration, &format)
        }
        Some("run-server") => {
            let (listener, app, session_store) = get_listener_and_application(&configuration).await;
            cli::run_server::run_server(&configuration, listener, app, session_store).await
        }
        Some("migrate") => {
            if let Err(error) = migrate(&configuration, &registrations).await {
                eprintln!("Migration failed: {error}");
                std::process::exit(1);
            }
        }
        Some("show-migrations") => {
            if let Err(error) = show_migrations(&configuration, &registrations).await {
                eprintln!("Could not show migrations: {error}");
                std::process::exit(1);
            }
        }
        Some("collect-static") => {
            let matches = args.get_subcommand_matches();
            let destination = matches
                .get_one::<std::path::PathBuf>("destination")
                .or(configuration.staticfiles.output_dir.as_ref());
            let Some(destination) = destination else {
                eprintln!("Error: no destination configured for collect-static.");
                eprintln!(
                    "Set [staticfiles].output_dir in the config file or pass --destination <DIR>."
                );
                std::process::exit(2);
            };
            let dry_run = matches.get_flag("dry-run");
            if let Err(error) = lahak::core::cli::collect_static::collect_static(
                &registrations,
                destination,
                dry_run,
            ) {
                eprintln!("Failed to collect static assets: {error}");
                std::process::exit(1);
            }
        }
        Some(command_name) => {
            // Try to handle as an app command
            let handled = lahak::core::app::handle_cli_command(
                command_name,
                args.get_subcommand_matches(),
                &configuration,
                &registrations,
            )
            .await;

            if !handled {
                eprintln!("Unknown command: {}", command_name);
                std::process::exit(1);
            }
        }
        None => {
            // This shouldn't happen due to arg_required_else_help, but just in case
            eprintln!("No command provided");
            std::process::exit(1);
        }
    }
}
