use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(author, version, about, arg_required_else_help = true)]
pub struct Args {
    #[arg(short, long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Run the http server
    RunServer,
    /// Dump configuration to stdout
    DumpConfig {
        /// The configuration format
        #[arg(
            short, long, value_name = "FORMAT", default_value_t = Format::Toml,
        )]
        format: Format,
    },
    /// Apply DB migrations
    Migrate,
    /// Show the migrations
    ShowMigrations,
    /// Create a new user
    CreateUser {
        #[arg(short, long)]
        username: String,
        #[arg(short, long)]
        email: String,
        /// User can access admin pages
        #[arg(long)]
        admin: bool,
        /// User is granted all permissions
        #[arg(long)]
        superuser: bool,
    },
}

#[derive(ValueEnum, Copy, Clone, Debug, PartialEq, Eq)]
pub enum Format {
    Toml,
    Yaml,
}

impl std::fmt::Display for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.to_possible_value()
            .expect("no values are skipped")
            .get_name()
            .fmt(f)
    }
}
