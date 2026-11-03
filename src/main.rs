mod cli_commands;

use lahak::core::cli::args::Args;
use lahak::core::configuration;
use lahak::core::telemetry::{get_subscriber, init_subscriber};
use lahak::server::register_apps;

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

    // Parse with built-in and app-provided commands available.
    let commands = cli_commands::commands();
    let clap_commands = cli_commands::clap_commands(&commands);
    let args = Args::parse(&registrations, &clap_commands);

    let subscriber = get_subscriber("info".into());
    init_subscriber(subscriber);

    cli_commands::dispatch(&commands, &args, &configuration, &registrations).await;
}
