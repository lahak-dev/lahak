//! Application settings loaded from defaults, files, and environment variables.

use super::defaults;
use crate::mail::EmailAddress;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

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
    /// Project check configuration.
    pub checks: ChecksSettings,
    /// Outgoing email settings.
    pub email: EmailSettings,
}

/// Configuration for `lahak check`.
#[derive(Deserialize, Serialize, Clone, Default)]
#[serde(default)]
pub struct ChecksSettings {
    /// Check IDs that should be suppressed from output.
    pub silenced: Vec<String>,
}

/// Built-in email delivery backends.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EmailBackendKind {
    /// Print formatted messages to standard output.
    #[default]
    Console,
    /// Deliver through an SMTP relay.
    Smtp,
    /// Write messages to a directory as `.eml` files.
    File,
    /// Capture messages in memory.
    Memory,
    /// Reject every message.
    Disabled,
}

impl EmailBackendKind {
    /// Stable configuration name for diagnostics.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Smtp => "smtp",
            Self::File => "file",
            Self::Memory => "memory",
            Self::Disabled => "disabled",
        }
    }
}

/// TLS mode for the SMTP backend.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EmailTls {
    /// Plain SMTP, suitable only for local development relays.
    None,
    /// Upgrade the connection with STARTTLS.
    #[default]
    #[serde(alias = "start_tls", alias = "tls")]
    StartTls,
    /// Connect with implicit TLS (SMTPS).
    #[serde(alias = "ssl")]
    Implicit,
}

/// Outgoing email settings.
#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct EmailSettings {
    /// Selected delivery backend.
    pub backend: EmailBackendKind,
    /// Default sender used when a message does not set one explicitly.
    pub from: String,
    /// SMTP relay hostname.
    pub host: String,
    /// SMTP relay port. When omitted, the port is derived from `tls`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// SMTP authentication username.
    pub username: String,
    /// SMTP authentication password.
    pub password: String,
    /// SMTP TLS mode.
    pub tls: EmailTls,
    /// Directory used by the file backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<PathBuf>,
    /// SMTP timeout in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

impl EmailSettings {
    /// Effective SMTP port, applying the TLS mode's conventional default.
    pub fn effective_port(&self) -> u16 {
        self.port.unwrap_or(match self.tls {
            EmailTls::Implicit => 465,
            EmailTls::StartTls => 587,
            EmailTls::None => 25,
        })
    }

    /// Configured SMTP timeout.
    pub fn timeout(&self) -> Option<Duration> {
        self.timeout_secs.map(Duration::from_secs)
    }

    /// Validate the selected backend's required settings.
    pub fn validate(&self) -> Result<(), String> {
        EmailAddress::parse(&self.from)
            .map_err(|error| format!("email.from is invalid: {error}"))?;

        if self.port == Some(0) {
            return Err("email.port must be greater than zero".to_owned());
        }

        if self.timeout_secs == Some(0) {
            return Err("email.timeout_secs must be greater than zero".to_owned());
        }

        match self.backend {
            EmailBackendKind::Smtp => {
                if self.host.trim().is_empty() {
                    return Err("email.host is required for the SMTP backend".to_owned());
                }
                if self.username.is_empty() && !self.password.is_empty() {
                    return Err("email.username is required when email.password is set".to_owned());
                }
            }
            EmailBackendKind::File => {
                if self
                    .file_path
                    .as_ref()
                    .is_none_or(|path| path.as_os_str().is_empty())
                {
                    return Err("email.file_path is required for the file backend".to_owned());
                }
            }
            EmailBackendKind::Console | EmailBackendKind::Memory | EmailBackendKind::Disabled => {}
        }

        Ok(())
    }
}

impl Default for EmailSettings {
    fn default() -> Self {
        Self {
            backend: EmailBackendKind::Console,
            from: defaults::DEFAULT_EMAIL_FROM.to_string(),
            host: defaults::DEFAULT_EMAIL_HOST.to_string(),
            port: None,
            username: String::new(),
            password: String::new(),
            tls: EmailTls::StartTls,
            file_path: None,
            timeout_secs: None,
        }
    }
}

impl Settings {
    /// Validate security-sensitive configuration.
    ///
    /// A production deployment must provide a stable master signing secret so
    /// CSRF tokens and future signed values work across instances and restarts.
    pub fn validate(&self) -> Result<(), String> {
        const MIN_SECRET_LENGTH: usize = 32;

        match self.application.secret_key.as_deref() {
            Some(secret) if secret.len() < MIN_SECRET_LENGTH => {
                return Err(format!(
                    "application.secret_key must be at least {MIN_SECRET_LENGTH} bytes"
                ));
            }
            None if self.application.production => {
                return Err(
                    "application.secret_key is required when application.production is true"
                        .to_owned(),
                );
            }
            None if !self.application.secret_key_fallbacks.is_empty() => {
                return Err(
                    "application.secret_key_fallbacks requires application.secret_key".to_owned(),
                );
            }
            _ => {}
        }

        for (index, fallback) in self.application.secret_key_fallbacks.iter().enumerate() {
            if fallback.len() < MIN_SECRET_LENGTH {
                return Err(format!(
                    "application.secret_key_fallbacks[{index}] must be at least {MIN_SECRET_LENGTH} bytes"
                ));
            }
        }

        if self.application.max_request_body_bytes == 0 {
            return Err("application.max_request_body_bytes must be greater than zero".to_owned());
        }

        if self.i18n.language_prefix != LanguagePrefixMode::None && !self.i18n.enabled {
            return Err(
                "i18n.language_prefix requires i18n.enabled when it is not `none`".to_owned(),
            );
        }

        for (index, host) in self.application.allowed_hosts.iter().enumerate() {
            if host.trim().is_empty() {
                return Err(format!(
                    "application.allowed_hosts[{index}] must not be empty"
                ));
            }
        }

        self.email.validate()?;

        Ok(())
    }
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
    /// Public base URL used by features that need absolute URLs.
    ///
    /// Password reset emails use this value to build reset links, so it must
    /// be the origin visitors can reach the site on.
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
    /// Master signing secret for CSRF and other application tokens.
    ///
    /// Production must provide at least 32 bytes of cryptographically random
    /// data. Development falls back to a random per-process secret when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_key: Option<String>,
    /// Previous master secrets used only to verify existing values during
    /// rotation. The current `secret_key` is always used for new values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secret_key_fallbacks: Vec<String>,
    /// URL prefix where the host mounts the admin site.
    pub admin_url: String,
    /// Redirect requests to the same path with the trailing slash toggled when
    /// the alternate route exists.
    pub append_slash: bool,
    /// Maximum request body size accepted by body extractors, in bytes.
    #[serde(default = "default_max_request_body_bytes")]
    pub max_request_body_bytes: usize,
    /// Host names accepted by the built-in Host header validation.
    ///
    /// Empty disables framework validation and leaves Host checking to the
    /// deployment proxy. Entries are matched case-insensitively; a port is
    /// ignored for matching.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_hosts: Vec<String>,
}

fn default_max_request_body_bytes() -> usize {
    2 * 1024 * 1024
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
            secret_key: None,
            secret_key_fallbacks: Vec::new(),
            admin_url: defaults::DEFAULT_ADMIN_URL.to_string(),
            append_slash: defaults::DEFAULT_APPEND_SLASH,
            max_request_body_bytes: default_max_request_body_bytes(),
            allowed_hosts: Vec::new(),
        }
    }
}

/// How the selected language appears in content URLs.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LanguagePrefixMode {
    /// Language-neutral URLs. The language is negotiated per request.
    #[default]
    #[serde(alias = "off", alias = "disabled")]
    None,
    /// The default language is unprefixed; other languages use a prefix.
    ///
    /// For example, `en-US` may be served at `/posts/` and Hebrew at
    /// `/he/posts/`. The prefixed form of the default language redirects to
    /// the unprefixed URL.
    Optional,
    /// Every content URL includes a language prefix.
    ///
    /// For example, `/posts/` redirects to `/en/posts/` when `en-US` is the
    /// default language.
    Required,
}

/// Language and text-direction settings.
#[derive(Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct I18nSettings {
    /// Whether request language negotiation is enabled.
    ///
    /// When disabled, the site always renders in `language`. Translation
    /// catalogs remain available, and the language-switching route is not
    /// mounted.
    pub enabled: bool,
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
    /// Whether content URLs include a language prefix.
    pub language_prefix: LanguagePrefixMode,
}

impl Default for I18nSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            language: defaults::DEFAULT_LANGUAGE.to_string(),
            supported_languages: defaults::DEFAULT_SUPPORTED_LANGUAGES
                .iter()
                .map(|language| (*language).to_string())
                .collect(),
            direction: defaults::DEFAULT_DIRECTION.to_string(),
            language_prefix: LanguagePrefixMode::None,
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
    /// certificate unless `verify_tls` is also enabled.
    pub require_tls: bool,
    /// Verify the PostgreSQL server certificate and hostname.
    ///
    /// Uses SQLx's `verify-full` TLS mode with the system certificate roots.
    pub verify_tls: bool,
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
            verify_tls: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ApplicationSettings, EmailBackendKind, EmailSettings, EmailTls, Settings,
        StaticFilesSettings,
    };

    #[test]
    fn append_slash_is_enabled_by_default() {
        assert!(ApplicationSettings::default().append_slash);
    }

    #[test]
    fn language_prefix_defaults_to_none() {
        assert_eq!(
            super::LanguagePrefixMode::default(),
            super::LanguagePrefixMode::None
        );
    }

    #[test]
    fn language_prefixes_require_enabled_i18n() {
        let mut settings = Settings::default();
        settings.i18n.enabled = false;
        settings.i18n.language_prefix = super::LanguagePrefixMode::Required;

        assert!(settings.validate().is_err());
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

    #[test]
    fn production_requires_a_secret_key() {
        let mut settings = Settings::default();
        settings.application.production = true;

        assert!(settings.validate().is_err());

        settings.application.secret_key = Some("a".repeat(32));
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn secret_keys_have_a_minimum_length() {
        let mut settings = Settings::default();
        settings.application.secret_key = Some("short".to_owned());
        assert!(settings.validate().is_err());

        settings.application.secret_key = Some("a".repeat(32));
        settings.application.secret_key_fallbacks = vec!["short".to_owned()];
        assert!(settings.validate().is_err());
    }

    #[test]
    fn fallbacks_require_a_current_secret() {
        let mut settings = Settings::default();
        settings.application.secret_key_fallbacks = vec!["a".repeat(32)];

        assert!(settings.validate().is_err());
    }

    #[test]
    fn request_body_limit_must_be_positive() {
        let mut settings = Settings::default();
        settings.application.max_request_body_bytes = 0;

        assert!(settings.validate().is_err());
    }

    #[test]
    fn email_defaults_are_development_friendly() {
        let email = EmailSettings::default();

        assert_eq!(email.backend, EmailBackendKind::Console);
        assert_eq!(email.tls, EmailTls::StartTls);
        assert_eq!(email.effective_port(), 587);
        assert!(email.validate().is_ok());
    }

    #[test]
    fn smtp_requires_a_host() {
        let mut email = EmailSettings {
            backend: EmailBackendKind::Smtp,
            ..EmailSettings::default()
        };
        email.host.clear();

        assert!(email.validate().is_err());
    }

    #[test]
    fn file_backend_requires_a_path() {
        let email = EmailSettings {
            backend: EmailBackendKind::File,
            ..EmailSettings::default()
        };

        assert!(email.validate().is_err());
    }

    #[test]
    fn email_from_must_be_valid() {
        let email = EmailSettings {
            from: "not an address".to_owned(),
            ..EmailSettings::default()
        };

        assert!(email.validate().is_err());
    }

    #[test]
    fn tls_modes_have_conventional_default_ports() {
        assert_eq!(
            EmailSettings {
                tls: EmailTls::Implicit,
                ..EmailSettings::default()
            }
            .effective_port(),
            465
        );
        assert_eq!(
            EmailSettings {
                tls: EmailTls::None,
                ..EmailSettings::default()
            }
            .effective_port(),
            25
        );
        assert_eq!(
            EmailSettings {
                port: Some(2525),
                ..EmailSettings::default()
            }
            .effective_port(),
            2525
        );
    }

    #[test]
    fn email_configuration_deserializes_backend_and_tls_names() {
        let settings: Settings = toml::from_str(
            r#"
            [email]
            backend = "smtp"
            tls = "implicit"
            host = "smtp.example.com"
            port = 2525
            "#,
        )
        .unwrap();

        assert_eq!(settings.email.backend, EmailBackendKind::Smtp);
        assert_eq!(settings.email.tls, EmailTls::Implicit);
        assert_eq!(settings.email.host, "smtp.example.com");
        assert_eq!(settings.email.port, Some(2525));
    }
}
