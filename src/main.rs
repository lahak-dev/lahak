use clap::Parser;
use lahak::cli;
use lahak::cli::args::{Args, Commands};
use lahak::cli::migrate::{migrate, show_migrations};
use lahak::cli::users::create_user;
use lahak::core::configuration;
use lahak::core::telemetry::{get_subscriber, init_subscriber};
use lahak::server::get_listener_and_application;

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let configuration =
        configuration::get_configuration(&args.config).expect("Error getting configuration");

    let subscriber = get_subscriber("lahak=info,tower_http=trace,axum::rejection=trace".into());
    init_subscriber(subscriber);

    match &args.command {
        Some(Commands::DumpConfig { format }) => {
            cli::dump_config::dump_config(&configuration, format)
        }
        Some(Commands::RunServer) => {
            let (listener, app, session_store) = get_listener_and_application(&configuration).await;
            cli::run_server::run_server(&configuration, listener, app, session_store).await
        }
        Some(Commands::Migrate) => migrate(&configuration).await,
        Some(Commands::ShowMigrations) => show_migrations(&configuration).await,
        Some(Commands::CreateUser {
            username,
            email,
            admin,
            superuser,
        }) => create_user(&configuration, username, email, *admin, *superuser).await,
        None => {}
    }
}
