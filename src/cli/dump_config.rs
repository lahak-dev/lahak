use std::io::{self, Write};

use crate::core::configuration::settings::Settings;

/// Runs the `dump-config` cli command
pub fn dump_config(configuration: &Settings, format: &super::args::Format) {
    let mut stdout = io::stdout().lock();
    let formatted = match format {
        crate::cli::args::Format::Toml => toml::to_string_pretty(configuration)
            .expect("Could not serialize configutation to toml"),
        crate::cli::args::Format::Yaml => {
            serde_yaml::to_string(configuration).expect("Could not serialize configutation to yaml")
        }
    };
    stdout
        .write_all(formatted.as_bytes())
        .expect("Could not write configuration to stdout");
}
