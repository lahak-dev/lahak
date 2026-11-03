use lahak_demo::core::app::CliCommandRegistry;
use lahak_demo::core::cli::args::Args;
use lahak_demo::core::configuration;
use lahak_demo::core::telemetry::{get_subscriber, init_subscriber};
use lahak_demo::server::register_apps;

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

    let registrations = register_apps();

    // Register built-in and app-provided commands in one CLI registry.
    let mut commands = CliCommandRegistry::default();
    commands
        .register_apps(&registrations)
        .expect("invalid app registrations");
    lahak_demo::core::cli::commands::register(&mut commands);
    lahak_demo::server::register_cli_commands(&mut commands);
    let args = Args::parse(&commands);

    let subscriber = get_subscriber("info".into());
    init_subscriber(subscriber);

    match args.command.as_deref() {
        Some(command_name) => {
            if !commands
                .dispatch(
                    command_name,
                    args.get_subcommand_matches(),
                    &configuration,
                    &registrations,
                )
                .await
            {
                eprintln!("Unknown command: {command_name}");
                std::process::exit(1);
            }
        }
        None => {
            eprintln!("No command provided");
            std::process::exit(1);
        }
    }
}
