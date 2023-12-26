mod cli;
mod configuration;

use clap::Parser;
use cli::{Cli, Commands};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let configuration =
        configuration::get_configuration(&cli.config).expect("Error getting configuration");

    match &cli.command {
        Some(Commands::DumpConfig { format }) => cli::dump_config(&configuration, format),
        Some(Commands::RunServer) => todo!(),
        None => {}
    }
}
