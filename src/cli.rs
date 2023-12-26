use std::{
    io::{self, Write},
    path::PathBuf,
};

use clap::{Parser, Subcommand, ValueEnum};

use crate::configuration::Settings;

#[derive(Parser)]
#[command(author, version, about, arg_required_else_help = true)]
pub struct Cli {
    #[arg(short, long, value_name = "FILE")]
    pub config: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    RunServer,
    /// Dump configuration to stdout
    DumpConfig {
        /// The configuration format
        #[arg(
            short, long, value_name = "FORMAT", default_value_t = Format::Toml,
        )]
        format: Format,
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

pub fn dump_config(configuration: &Settings, format: &Format) {
    let mut stdout = io::stdout().lock();
    let formatted = match format {
        Format::Toml => toml::to_string_pretty(configuration)
            .expect("Could not serialize configutation to toml"),
        Format::Yaml => {
            serde_yaml::to_string(configuration).expect("Could not serialize configutation to yaml")
        }
    };
    stdout
        .write_all(formatted.as_bytes())
        .expect("Could not write configuration to stdout");
}
