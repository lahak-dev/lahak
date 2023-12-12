mod cli;

use clap::Parser;
use cli::Cli;

#[tokio::main]
async fn main() {
    let _cli = Cli::parse();
}
