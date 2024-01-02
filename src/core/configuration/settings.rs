use super::defaults;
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
    pub production: bool,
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
            production: defaults::DEFAULT_PRODUCTION,
        }
    }
}
