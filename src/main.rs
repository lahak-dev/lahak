use lahak::cli;
use lahak::cli::args::{Args, Format};
use lahak::cli::migrate::{migrate, show_migrations};
use lahak::core::app::AppRegistry;
use lahak::core::configuration;
use lahak::core::telemetry::{get_subscriber, init_subscriber};
use lahak::server::{get_listener_and_application, regiser_apps};

#[tokio::main]
async fn main() {
    // Create app registry first to collect commands from all apps
    let mut app_registry = AppRegistry::default();

    // We need a minimal configuration to register apps
    // First try to get config path from args if provided, otherwise use default
    let config_path = std::env::args()
        .skip(1)
        .position(|arg| arg == "-c" || arg == "--config")
        .and_then(|pos| std::env::args().nth(pos + 2))
        .map(std::path::PathBuf::from);

    let configuration =
        configuration::get_configuration(&config_path).expect("Error getting configuration");

    // Register all apps so they can provide their CLI commands
    regiser_apps(&configuration, &mut app_registry);

    // Now parse args with all app commands available
    let args = Args::parse_with_registry(&app_registry);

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
        Some("migrate") => migrate(&configuration).await,
        Some("show-migrations") => show_migrations(&configuration).await,
        Some(command_name) => {
            // Try to handle as an app command
            let handled = app_registry
                .handle_cli_command(command_name, args.get_subcommand_matches(), &configuration)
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
