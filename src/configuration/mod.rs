mod defaults;
use std::path::PathBuf;

use figment::{
    providers::{Env, Format, Serialized, Toml, Yaml},
    Figment,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct Settings {
    pub application: ApplicationSettings,
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct ApplicationSettings {
    pub port: u16,
    pub host: String,
    pub base_url: String,
    pub language: String,
    pub direction: String,
    pub site_name: String,
    pub debug: bool,
}

impl Default for ApplicationSettings {
    fn default() -> Self {
        Self {
            port: defaults::DEFAULT_PORT,
            host: defaults::DEFAULT_HOST.into(),
            base_url: defaults::DEFAULT_BASE_URL.into(),
            language: defaults::DEFAULT_LANGUAGE.into(),
            direction: defaults::DEFAULT_DIRECTION.into(),
            site_name: defaults::DEFAULT_SITE_NAME.into(),
            debug: defaults::DEFAULT_DEBUG,
        }
    }
}

pub fn get_configuration(config_file: &Option<PathBuf>) -> Result<Settings, figment::Error> {
    let mut settings_figment = Figment::from(Serialized::defaults(Settings::default()));
    if let Some(config_path) = config_file {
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
