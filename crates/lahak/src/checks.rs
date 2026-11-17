//! Built-in project checks and the `check` command.

use std::collections::HashSet;

use async_trait::async_trait;
use axum::http::header::CONTENT_SECURITY_POLICY;
use clap::{ArgMatches, Command};

use lahak_core::app::{validate_registrations, AppRegistration, HostCliCommandHandler};
use lahak_core::checks::{
    fails_at, Check, CheckContext, CheckLevel, CheckMessage, CheckOptions, CheckRegistry,
};
use lahak_core::configuration::Settings;
use lahak_core::http::owasp_headers;

const CONFIG_CHECKS: ConfigChecks = ConfigChecks;
const SECURITY_CHECKS: SecurityChecks = SecurityChecks;
const DEPLOY_CONFIG_CHECKS: DeployConfigChecks = DeployConfigChecks;
const DEPLOY_SECURITY_CHECKS: DeploySecurityChecks = DeploySecurityChecks;

struct ConfigChecks;

#[async_trait]
impl Check for ConfigChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["config"]
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        let settings = context.settings;
        let mut messages = Vec::new();

        if let Err(error) = validate_registrations(context.registrations) {
            messages.push(
                CheckMessage::new(CheckLevel::Error, "lahak.config.E001", error.to_string())
                    .hint("Fix the app registration before starting the server."),
            );
        }

        let admin_url = &settings.application.admin_url;
        if admin_url.is_empty()
            || !admin_url.starts_with('/')
            || admin_url == "/"
            || admin_url.starts_with("//")
            || admin_url
                .split('/')
                .any(|segment| segment == "." || segment == "..")
        {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Error,
                    "lahak.config.E002",
                    format!("invalid admin_url `{admin_url}`"),
                )
                .hint("Use a local path such as `/admin`, not `/`, `//`, or a traversal path."),
            );
        }

        let direction = settings.i18n.direction.to_ascii_lowercase();
        if direction != "ltr" && direction != "rtl" {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.config.W004",
                    format!("unsupported i18n direction `{}`", settings.i18n.direction),
                )
                .hint("Use `ltr` or `rtl`."),
            );
        }

        if settings
            .i18n
            .language
            .parse::<unic_langid::LanguageIdentifier>()
            .is_err()
        {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.config.W004",
                    format!("invalid default language `{}`", settings.i18n.language),
                )
                .hint("Use a BCP 47 language identifier such as `en-US`."),
            );
        }

        if settings.i18n.supported_languages.is_empty() {
            messages.push(CheckMessage::new(
                CheckLevel::Warning,
                "lahak.config.W005",
                "i18n.supported_languages is empty",
            ));
        }
        let mut languages = HashSet::new();
        for language in &settings.i18n.supported_languages {
            if language.parse::<unic_langid::LanguageIdentifier>().is_err() {
                messages.push(
                    CheckMessage::new(
                        CheckLevel::Warning,
                        "lahak.config.W004",
                        format!("invalid supported language `{language}`"),
                    )
                    .hint("Use BCP 47 language identifiers such as `en-US`."),
                );
            }
            if !languages.insert(language.to_ascii_lowercase()) {
                messages.push(CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.config.W004",
                    format!("duplicate supported language `{language}`"),
                ));
            }
        }

        messages
    }
}

struct SecurityChecks;

#[async_trait]
impl Check for SecurityChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["security", "config"]
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        let mut messages = Vec::new();
        check_secret_key(context.settings, &mut messages);
        messages
    }
}

struct DeployConfigChecks;

#[async_trait]
impl Check for DeployConfigChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["config", "deploy"]
    }

    fn deploy_only(&self) -> bool {
        true
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        let settings = context.settings;
        let mut messages = Vec::new();

        if !settings.application.production {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.config.W001",
                    "application.production is false",
                )
                .hint("Set production = true for a deployed instance."),
            );
        }

        if settings.application.debug {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.config.W002",
                    "application.debug is true",
                )
                .hint("Disable debug mode in deployment."),
            );
        }

        if !settings.application.base_url.starts_with("https://") {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.config.W003",
                    "application.base_url is not HTTPS",
                )
                .hint("Set base_url to the public HTTPS URL."),
            );
        }

        messages
    }
}

struct DeploySecurityChecks;

#[async_trait]
impl Check for DeploySecurityChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["security", "deploy"]
    }

    fn deploy_only(&self) -> bool {
        true
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        let settings = context.settings;
        let mut messages = Vec::new();

        if !settings.application.production && settings.application.secret_key.is_none() {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Error,
                    "lahak.security.E001",
                    "application.secret_key is required for deployment",
                )
                .hint("Provide a stable random secret through the environment or secret manager."),
            );
        }

        if !settings.database.require_tls {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.security.W003",
                    "database.require_tls is false",
                )
                .hint("Require TLS for database connections in deployment."),
            );
        }

        let headers = owasp_headers::headers();
        if let Some(csp) = headers
            .get(CONTENT_SECURITY_POLICY)
            .and_then(|value| value.to_str().ok())
        {
            let missing = [
                "default-src",
                "object-src",
                "frame-ancestors",
                "base-uri",
                "form-action",
            ]
            .into_iter()
            .filter(|directive| !csp.contains(directive))
            .collect::<Vec<_>>();
            if !missing.is_empty() {
                messages.push(
                    CheckMessage::new(
                        CheckLevel::Warning,
                        "lahak.security.W005",
                        format!("CSP is missing directives: {}", missing.join(", ")),
                    )
                    .hint("Add the missing directives to the production CSP."),
                );
            }
        } else {
            messages.push(CheckMessage::new(
                CheckLevel::Warning,
                "lahak.security.W005",
                "Content-Security-Policy is missing",
            ));
        }

        if headers
            .get(lahak_core::http::owasp_headers::CLEAR_SITE_DATA)
            .is_some()
        {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.security.W006",
                    "Clear-Site-Data is sent on ordinary responses",
                )
                .hint("Send Clear-Site-Data only on logout."),
            );
        }

        if !matches!(
            settings.application.host.as_str(),
            "127.0.0.1" | "localhost" | "::1" | "[::1]"
        ) {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.security.W007",
                    "Host header validation is delegated to the deployment proxy",
                )
                .hint(
                    "Configure the reverse proxy to validate the Host header, or silence this check.",
                ),
            );
        }

        messages
    }
}

fn check_secret_key(settings: &Settings, messages: &mut Vec<CheckMessage>) {
    let app = &settings.application;

    match app.secret_key.as_deref() {
        Some(secret) => {
            if secret.len() < 32 {
                messages.push(
                    CheckMessage::new(
                        CheckLevel::Error,
                        "lahak.security.E001",
                        "application.secret_key is shorter than 32 bytes",
                    )
                    .hint("Generate at least 32 random bytes with a CSPRNG."),
                );
            } else if weak_secret(secret) {
                messages.push(
                    CheckMessage::new(
                        CheckLevel::Error,
                        "lahak.security.E001",
                        "application.secret_key has too little variety",
                    )
                    .hint("Generate a random secret with a CSPRNG."),
                );
            }
        }
        None if app.production => {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Error,
                    "lahak.security.E001",
                    "application.secret_key is required in production",
                )
                .hint("Provide a stable random secret through the environment or secret manager."),
            );
        }
        None => {}
    }

    if !app.secret_key_fallbacks.is_empty() && app.secret_key.is_none() {
        messages.push(CheckMessage::new(
            CheckLevel::Error,
            "lahak.security.E002",
            "secret_key_fallbacks requires secret_key",
        ));
    }

    for (index, fallback) in app.secret_key_fallbacks.iter().enumerate() {
        if fallback.len() < 32 || weak_secret(fallback) {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.security.W002",
                    format!("secret_key_fallbacks[{index}] is weak"),
                )
                .hint("Fallback keys must be at least 32 random bytes."),
            );
        }
    }
}

fn weak_secret(secret: &str) -> bool {
    let unique = secret.chars().collect::<HashSet<_>>();
    unique.len() < 5
        || secret.starts_with("changeme")
        || secret.starts_with("insecure")
        || secret.starts_with("development")
}

/// Run the built-in and app-contributed checks.
pub async fn run_checks(
    settings: &Settings,
    registrations: &[AppRegistration],
    deploy: bool,
    tags: Vec<String>,
) -> Vec<CheckMessage> {
    let options = CheckOptions {
        deploy,
        tags,
        silenced: settings.checks.silenced.clone(),
    };
    let context = CheckContext {
        settings,
        registrations,
    };
    let registry = check_registry(registrations);
    registry.run(&context, &options).await
}

fn check_registry<'a>(registrations: &'a [AppRegistration]) -> CheckRegistry<'a> {
    let mut registry = CheckRegistry::new();
    registry.register(&CONFIG_CHECKS);
    registry.register(&SECURITY_CHECKS);
    registry.register(&DEPLOY_CONFIG_CHECKS);
    registry.register(&DEPLOY_SECURITY_CHECKS);
    for app in registrations {
        for check in app.checks() {
            registry.register(check.as_ref());
        }
    }
    registry
}

fn print_messages(messages: &[CheckMessage]) {
    for message in messages {
        println!(
            "{} {}: {}",
            message.level.label(),
            message.id,
            message.message
        );
        if let Some(context) = &message.context {
            println!("  context: {context}");
        }
        if let Some(hint) = &message.hint {
            println!("  hint: {hint}");
        }
    }

    if messages.is_empty() {
        println!("No issues found.");
    }
}

/// CLI command for `lahak check`.
pub struct CheckCommand;

#[async_trait]
impl HostCliCommandHandler for CheckCommand {
    async fn handle_command(
        &self,
        _command_name: &str,
        matches: &ArgMatches,
        settings: &Settings,
        registrations: &[AppRegistration],
    ) {
        if matches.get_flag("list-tags") {
            for tag in check_registry(registrations).tags() {
                println!("{tag}");
            }
            return;
        }

        let fail_level = match CheckLevel::parse(
            matches
                .get_one::<String>("fail-level")
                .map(String::as_str)
                .unwrap_or("error"),
        ) {
            Some(level) => level,
            None => {
                eprintln!("invalid --fail-level; use debug, info, warning, error, or critical");
                std::process::exit(2);
            }
        };

        let tags = matches
            .get_many::<String>("tag")
            .map(|values| values.cloned().collect())
            .unwrap_or_default();
        let messages = run_checks(settings, registrations, matches.get_flag("deploy"), tags).await;
        print_messages(&messages);

        if fails_at(&messages, fail_level) {
            std::process::exit(1);
        }
    }
}

pub fn check_command() -> Command {
    Command::new("check")
        .about("Check the project for common configuration and security problems")
        .arg(
            clap::Arg::new("tag")
                .long("tag")
                .short('t')
                .action(clap::ArgAction::Append)
                .value_name("TAG")
                .help("Run only checks with this tag"),
        )
        .arg(
            clap::Arg::new("deploy")
                .long("deploy")
                .action(clap::ArgAction::SetTrue)
                .help("Include deployment-only security checks"),
        )
        .arg(
            clap::Arg::new("list-tags")
                .long("list-tags")
                .action(clap::ArgAction::SetTrue)
                .help("List available check tags"),
        )
        .arg(
            clap::Arg::new("fail-level")
                .long("fail-level")
                .value_name("LEVEL")
                .default_value("error")
                .help("Lowest level that causes a non-zero exit"),
        )
}

/// Run checks before starting the server.
pub async fn run_server_checks(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> Vec<CheckMessage> {
    run_checks(
        settings,
        registrations,
        settings.application.production,
        Vec::new(),
    )
    .await
}

pub fn print_check_messages(messages: &[CheckMessage]) {
    print_messages(messages);
}

#[cfg(test)]
mod tests {
    use super::*;
    use lahak_core::configuration::Settings;

    async fn config_messages(settings: &Settings) -> Vec<CheckMessage> {
        let context = CheckContext {
            settings,
            registrations: &[],
        };
        ConfigChecks.run(&context).await
    }

    async fn security_messages(settings: &Settings) -> Vec<CheckMessage> {
        let context = CheckContext {
            settings,
            registrations: &[],
        };
        SecurityChecks.run(&context).await
    }

    async fn deploy_messages(settings: &Settings) -> Vec<CheckMessage> {
        let context = CheckContext {
            settings,
            registrations: &[],
        };
        let mut messages = DeployConfigChecks.run(&context).await;
        messages.extend(DeploySecurityChecks.run(&context).await);
        messages
    }

    #[tokio::test]
    async fn default_development_config_has_no_config_errors() {
        let messages = config_messages(&Settings::default()).await;
        assert!(
            messages
                .iter()
                .all(|message| message.level < CheckLevel::Error),
            "{messages:?}"
        );
    }

    #[tokio::test]
    async fn invalid_admin_url_is_an_error() {
        let mut settings = Settings::default();
        settings.application.admin_url = "/".to_owned();
        let messages = config_messages(&settings).await;
        assert!(messages
            .iter()
            .any(|message| message.id == "lahak.config.E002"));
    }

    #[tokio::test]
    async fn production_requires_a_secret_key() {
        let mut settings = Settings::default();
        settings.application.production = true;
        let messages = security_messages(&settings).await;
        assert!(messages
            .iter()
            .any(|message| message.id == "lahak.security.E001"));
    }

    #[tokio::test]
    async fn deploy_checks_flag_unsafe_defaults() {
        let messages = deploy_messages(&Settings::default()).await;
        let ids = messages
            .iter()
            .map(|message| message.id)
            .collect::<Vec<_>>();
        assert!(ids.contains(&"lahak.config.W001"));
        assert!(ids.contains(&"lahak.config.W002"));
        assert!(ids.contains(&"lahak.config.W003"));
        assert!(ids.contains(&"lahak.security.E001"));
        assert!(ids.contains(&"lahak.security.W003"));
    }
}
