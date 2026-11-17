use std::io::{self, Write};

use crate::configuration::settings::Settings;

/// Runs the `dump-config` cli command
pub fn dump_config(configuration: &Settings) {
    let mut stdout = io::stdout().lock();
    let mut config_for_display = configuration.clone();
    config_for_display.database.password = String::from("********");
    let formatted = toml::to_string_pretty(&config_for_display)
        .expect("Could not serialize configuration to toml");
    stdout
        .write_all(formatted.as_bytes())
        .expect("Could not write configuration to stdout");
}
