use clap::Parser;
use lahak::cli;
use lahak::cli::args::{Args, Commands};
use lahak::core::configuration;
use lahak::server::get_listener_and_application;

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let configuration =
        configuration::get_configuration(&args.config).expect("Error getting configuration");

    match &args.command {
        Some(Commands::DumpConfig { format }) => {
            cli::dump_config::dump_config(&configuration, format)
        }
        Some(Commands::RunServer) => {
            let (listener, app) = get_listener_and_application(&configuration).await;
            cli::run_server::run_server(&configuration, listener, app).await
        }
        None => {}
    }
}
