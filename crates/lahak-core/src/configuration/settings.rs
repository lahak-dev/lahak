//! Application settings loaded from defaults, files, and environment variables.

use super::defaults;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Top-level application configuration, grouped by section.
#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(default)]
pub struct Settings {
    /// HTTP server, site, and admin settings.
    pub application: ApplicationSettings,
    /// PostgreSQL connection settings.
    pub database: DatabaseSettings,
    /// Language and text-direction settings.
    pub i18n: I18nSettings,
    /// Static asset collection settings.
    pub staticfiles: StaticFilesSettings,
}

/// Settings for collecting embedded static assets.
#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(default)]
pub struct StaticFilesSettings {
    /// Directory used by `collect-static` unless overridden on the command line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<PathBuf>,
}

/// HTTP server, site, and admin settings.
#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct ApplicationSettings {
    /// Port the HTTP server binds to.
    pub port: u16,
    /// Interface the HTTP server binds to.
    pub host: String,
    /// Public base URL reserved for features that need absolute URLs.
    ///
    /// Lahak does not currently consume this value.
    pub base_url: String,
    /// Site name exposed to templates through `TemplateMeta`.
    pub site_name: String,
    /// Debug flag exposed to templates through `TemplateMeta`.
    pub debug: bool,
    /// Marks the host as running in production.
    ///
    /// Hosts and scaffolds can use this to enable production-only behavior,
    /// such as additional security headers.
    pub production: bool,
    /// URL prefix where the host mounts the admin site.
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

/// Language and text-direction settings.
#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct I18nSettings {
    /// Default language used when a request does not select a supported
    /// language.
    pub language: String,
    /// Languages the application can serve, as BCP 47 identifiers.
    pub supported_languages: Vec<String>,
    /// Default text direction.
    ///
    /// Lahak selects `rtl` automatically for right-to-left languages such as
    /// Hebrew and Arabic.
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

/// PostgreSQL connection settings.
#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct DatabaseSettings {
    /// PostgreSQL user.
    pub username: String,
    /// PostgreSQL password.
    pub password: String,
    /// PostgreSQL port.
    pub port: u16,
    /// PostgreSQL host.
    pub host: String,
    /// Database used by the application, migrations, and session store.
    pub database_name: String,
    /// Require an encrypted PostgreSQL connection.
    ///
    /// When `false`, SQLx prefers TLS but allows falling back to a plaintext
    /// connection. When `true`, the connection fails if TLS is unavailable.
    ///
    /// This setting requires encryption but does not verify the server
    /// certificate.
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
