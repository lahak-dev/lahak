use {{crate_name}}::apps::register_apps;
use {{crate_name}}::core::app::CliCommandRegistry;
use {{crate_name}}::core::cli::args::Args;
use {{crate_name}}::core::configuration;
use {{crate_name}}::core::telemetry::{get_subscriber, init_subscriber};
use {{crate_name}}::server;

#[tokio::main]
async fn main() {
    let config_path = std::env::args()
        .skip(1)
        .position(|arg| arg == "-c" || arg == "--config")
        .and_then(|pos| std::env::args().nth(pos + 2))
        .map(std::path::PathBuf::from);
    let settings = configuration::get_configuration(&config_path)
        .expect("Error getting configuration");

    let registrations = register_apps();
    let mut commands = CliCommandRegistry::default();
    commands
        .register_apps(&registrations)
        .expect("invalid app registrations");
    {{crate_name}}::core::cli::commands::register(&mut commands);
    server::register_cli_commands(&mut commands);
    let args = Args::parse(&commands);

    let subscriber = get_subscriber("info".into());
    init_subscriber(subscriber);

    match args.command.as_deref() {
        Some(command_name) => {
            if !commands
                .dispatch(
                    command_name,
                    args.get_subcommand_matches(),
                    &settings,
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
