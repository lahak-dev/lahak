mod cli;
mod configuration;

use clap::Parser;
use cli::Cli;

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let _configuration =
        configuration::get_configuration(&cli.config).expect("Error getting configuration");
}
