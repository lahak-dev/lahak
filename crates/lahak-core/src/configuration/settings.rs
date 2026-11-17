use super::defaults;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(default)]
pub struct Settings {
    pub application: ApplicationSettings,
    pub database: DatabaseSettings,
    pub i18n: I18nSettings,
    pub staticfiles: StaticFilesSettings,
}

#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(default)]
pub struct StaticFilesSettings {
    /// Directory used by `collect-static` unless overridden on the command line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<PathBuf>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct ApplicationSettings {
    pub port: u16,
    pub host: String,
    pub base_url: String,
    pub site_name: String,
    pub debug: bool,
    pub production: bool,
    pub admin_url: String,
    /// Redirect requests to the same path with the trailing slash toggled when
    /// the alternate route exists.
    pub append_slash: bool,
}

impl Default for ApplicationSettings {
    fn default() -> Self {
        Self {
            port: defaults::DEFAULT_PORT,
            host: defaults::DEFAULT_HOST.to_string(),
            base_url: defaults::DEFAULT_BASE_URL.to_string(),
            site_name: defaults::DEFAULT_SITE_NAME.to_string(),
            debug: defaults::DEFAULT_DEBUG,
            production: defaults::DEFAULT_PRODUCTION,
            admin_url: defaults::DEFAULT_ADMIN_URL.to_string(),
            append_slash: defaults::DEFAULT_APPEND_SLASH,
        }
    }
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct I18nSettings {
    pub language: String,
    pub supported_languages: Vec<String>,
    pub direction: String,
}

impl Default for I18nSettings {
    fn default() -> Self {
        Self {
            language: defaults::DEFAULT_LANGUAGE.to_string(),
            supported_languages: defaults::DEFAULT_SUPPORTED_LANGUAGES
                .iter()
                .map(|language| (*language).to_string())
                .collect(),
            direction: defaults::DEFAULT_DIRECTION.to_string(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct DatabaseSettings {
    pub username: String,
    pub password: String,
    pub port: u16,
    pub host: String,
    pub database_name: String,
    pub require_tls: bool,
}

impl Default for DatabaseSettings {
    fn default() -> Self {
        Self {
            username: defaults::DEFAULT_DB_USER.to_string(),
            password: defaults::DEFAULT_DB_PASSWORD.to_string(),
            host: defaults::DEFAULT_DB_HOST.to_string(),
            port: defaults::DEFAULT_DB_PORT,
            database_name: defaults::DEFAULT_DB_NAME.to_string(),
            require_tls: defaults::DEFAULT_DB_REQUIRE_TLS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ApplicationSettings, Settings, StaticFilesSettings};

    #[test]
    fn append_slash_is_enabled_by_default() {
        assert!(ApplicationSettings::default().append_slash);
    }

    #[test]
    fn static_files_output_directory_is_optional_by_default() {
        assert_eq!(StaticFilesSettings::default().output_dir, None);
    }

    #[test]
    fn dumpable_default_configuration_omits_unset_staticfiles_destination() {
        let configuration = toml::to_string(&Settings::default()).unwrap();

        assert!(!configuration.contains("output_dir"));
    }
}
