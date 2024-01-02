mod cli;
mod core;
mod server;

use clap::Parser;
use cli::{Cli, Commands};
use core::configuration;

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let configuration =
        configuration::get_configuration(&cli.config).expect("Error getting configuration");

    match &cli.command {
        Some(Commands::DumpConfig { format }) => {
            configuration::cli_commands::dump_config(&configuration, format)
        }
        Some(Commands::RunServer) => server::run_server(&configuration).await,
        None => {}
    }
}
