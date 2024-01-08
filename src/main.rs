use clap::Parser;
use lahak::cli;
use lahak::cli::args::{Args, Commands};
use lahak::core::configuration;
use lahak::server;

#[tokio::main]
async fn main() {
    let args = Args::parse();
    let configuration =
        configuration::get_configuration(&args.config).expect("Error getting configuration");

    match &args.command {
        Some(Commands::DumpConfig { format }) => {
            cli::dump_config::dump_config(&configuration, format)
        }
        Some(Commands::RunServer) => server::run_server(&configuration).await,
        None => {}
    }
}
