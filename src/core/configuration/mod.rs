pub mod settings;

mod defaults;
pub use settings::Settings;
use std::{env, path::PathBuf};

use figment::{
    providers::{Env, Format, Serialized, Toml, Yaml},
    Figment,
};

/// Get the applications settings, with possible of defaults from `toml` or `yaml` file and/or
/// env vars like `LAHAK_APPLICATION__PORT=3030`.
///
/// Config file path can also be specified as env var, e.g: `LAHAK_SETTINGS=config/dev.toml`.
pub fn get_configuration(config_file: &Option<PathBuf>) -> Result<Settings, figment::Error> {
    let mut settings_figment = Figment::from(Serialized::defaults(Settings::default()));
    let mut tmp_config_file = config_file;
    let config_from_env = env::var("LAHAK_SETTINGS").map(|c| PathBuf::from(c)).ok();
    if config_file.is_none() {
        tmp_config_file = &config_from_env;
    }
    if let Some(config_path) = tmp_config_file {
        // for now we support yaml and toml
        let ext = config_path.extension().unwrap_or_default().to_str();
        match ext {
            Some("toml") => settings_figment = settings_figment.merge(Toml::file(config_path)),
            Some("yaml") | Some("yml") => {
                settings_figment = settings_figment.merge(Yaml::file(config_path))
            }
            _ => panic!("Unknown file extension provided for config, use toml or yaml"),
        };
    }
    settings_figment = settings_figment.merge(Env::prefixed("LAHAK_").split("__"));
    settings_figment.extract() // has to be extracted like that, to prevent complaining
}
