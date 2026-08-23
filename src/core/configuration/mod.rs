pub mod settings;

mod defaults;
pub use settings::Settings;
use std::{env, path::PathBuf};

use config::{Config, ConfigError, Environment, File};

/// Get the applications settings, with possible of defaults from `toml` or `yaml` file and/or
/// env vars like `LAHAK_APPLICATION__PORT=3030`.
///
/// Config file path can also be specified as env var, e.g: `LAHAK_SETTINGS=config/dev.toml`.
pub fn get_configuration(config_file: &Option<PathBuf>) -> Result<Settings, ConfigError> {
    let mut builder = Config::builder();

    let config_from_env = env::var("LAHAK_SETTINGS").map(PathBuf::from).ok();
    let tmp_config_file = config_file.as_ref().or(config_from_env.as_ref());

    if let Some(config_path) = tmp_config_file {
        // for now we support yaml and toml
        let ext = config_path.extension().unwrap_or_default().to_str();
        match ext {
            Some("toml") | Some("yaml") | Some("yml") => {
                builder = builder.add_source(File::from(config_path.as_path()).required(true));
            }
            _ => panic!("Unknown file extension provided for config, use toml or yaml"),
        };
    }

    builder = builder.add_source(
        Environment::with_prefix("LAHAK")
            .prefix_separator("_")
            .separator("__")
            .try_parsing(true),
    );

    builder.build()?.try_deserialize()
}

