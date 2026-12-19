//! Built-in project checks and the `check` command.

use std::collections::HashSet;

use async_trait::async_trait;
use axum::http::header::CONTENT_SECURITY_POLICY;
use clap::{ArgMatches, Command};
use sqlx::PgPool;

use lahak_core::app::{validate_registrations, AppRegistration, HostCliCommandHandler};
use lahak_core::checks::{
    fails_at, Check, CheckContext, CheckLevel, CheckMessage, CheckOptions, CheckRegistry,
};
use lahak_core::configuration::settings::{EmailBackendKind, EmailTls, LanguagePrefixMode};
use lahak_core::configuration::Settings;
use lahak_core::db::{try_get_db_conn, ConnOpts};
use lahak_core::http::owasp_headers;
use lahak_core::i18n::{validate_language_prefixes, LanguageUrlCatalog};
use lahak_core::migrations::{migration_status, validate_migrations};
use lahak_core::state::AppState;

const CONFIG_CHECKS: ConfigChecks = ConfigChecks;
const SECURITY_CHECKS: SecurityChecks = SecurityChecks;
const ADMIN_CHECKS: AdminChecks = AdminChecks;
const MIGRATION_CHECKS: MigrationChecks = MigrationChecks;
const DATABASE_CHECKS: DatabaseChecks = DatabaseChecks;
const DEPLOY_CONFIG_CHECKS: DeployConfigChecks = DeployConfigChecks;
const DEPLOY_SECURITY_CHECKS: DeploySecurityChecks = DeploySecurityChecks;
const DEPLOY_AUTH_CHECKS: DeployAuthChecks = DeployAuthChecks;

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

        if let Err(error) = settings.email.validate() {
            messages.push(
                CheckMessage::new(CheckLevel::Error, "lahak.config.E003", error)
                    .hint("Fix the [email] configuration before starting the server."),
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

        if settings.i18n.enabled {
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
        }

        if settings.i18n.language_prefix != LanguagePrefixMode::None && !settings.i18n.enabled {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Error,
                    "lahak.config.E004",
                    "i18n.language_prefix requires i18n.enabled",
                )
                .hint("Enable i18n or set i18n.language_prefix = \"none\"."),
            );
        } else {
            let supported = AppState::supported_languages(settings);
            match LanguageUrlCatalog::new(&settings.i18n, &supported) {
                Ok(catalog) => {
                    if let Err(error) =
                        validate_language_prefixes(settings, &catalog, context.registrations)
                    {
                        messages.push(
                            CheckMessage::new(CheckLevel::Error, "lahak.config.E004", error)
                                .hint(
                                    "Change i18n.supported_languages or rename the conflicting app route.",
                                ),
                        );
                    }
                }
                Err(error) => messages.push(
                    CheckMessage::new(CheckLevel::Error, "lahak.config.E004", error).hint(
                        "Use unique BCP 47 language identifiers and make the default language supported.",
                    ),
                ),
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

struct AdminChecks;

#[async_trait]
impl Check for AdminChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["admin"]
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        let mut messages = Vec::new();
        let admin_url = context.settings.application.admin_url.trim_end_matches('/');
        let mut model_names = HashSet::new();

        for app in context.registrations {
            let app_root = app.url_root().trim_end_matches('/');
            if !app_root.is_empty()
                && (admin_url == app_root || admin_url.starts_with(&format!("{app_root}/")))
            {
                messages.push(
                    CheckMessage::new(
                        CheckLevel::Warning,
                        "lahak.admin.W005",
                        format!(
                            "admin_url may collide with app `{}` at `{app_root}`",
                            app.id()
                        ),
                    )
                    .hint("Choose an admin URL that is not nested under an app route root."),
                );
            }

            for module in app.admin_modules() {
                let meta = module.metadata();
                if meta.model_name.is_empty()
                    || meta.model_name == "."
                    || meta.model_name == ".."
                    || meta.model_name.contains('/')
                {
                    messages.push(
                        CheckMessage::new(
                            CheckLevel::Error,
                            "lahak.admin.E001",
                            format!("invalid admin model name `{}`", meta.model_name),
                        )
                        .hint("Use a non-empty URL segment without `/` or traversal segments."),
                    );
                }

                if !model_names.insert(meta.model_name) {
                    messages.push(
                        CheckMessage::new(
                            CheckLevel::Error,
                            "lahak.admin.E001",
                            format!("duplicate admin model name `{}`", meta.model_name),
                        )
                        .hint("Admin model names must be unique across registered apps."),
                    );
                }

                if meta.list_columns.is_empty() {
                    messages.push(CheckMessage::new(
                        CheckLevel::Warning,
                        "lahak.admin.W001",
                        format!("admin model `{}` has no list columns", meta.model_name),
                    ));
                }

                let underscore = format!("{}_", meta.model_name);
                let dot = format!("{}.", meta.model_name);
                if !app.permissions().iter().any(|permission| {
                    permission.starts_with(&underscore) || permission.starts_with(&dot)
                }) {
                    messages.push(
                        CheckMessage::new(
                            CheckLevel::Warning,
                            "lahak.admin.W004",
                            format!(
                                "admin model `{}` has no matching model permissions in app `{}`",
                                meta.model_name,
                                app.id()
                            ),
                        )
                        .hint(
                            "Register model permissions or rely deliberately on superuser access.",
                        ),
                    );
                }

                let Some(list) = module.list_summary() else {
                    continue;
                };

                if list.per_page == 0 || list.per_page > 1_000 {
                    messages.push(
                        CheckMessage::new(
                            CheckLevel::Warning,
                            "lahak.admin.W003",
                            format!(
                                "admin model `{}` has per_page={} outside the safe range",
                                meta.model_name, list.per_page
                            ),
                        )
                        .hint("Use a page size between 1 and 1000."),
                    );
                }

                if list.default_ordering.is_empty() {
                    messages.push(
                        CheckMessage::new(
                            CheckLevel::Warning,
                            "lahak.admin.W002",
                            format!("admin model `{}` has no default ordering", meta.model_name),
                        )
                        .hint(
                            "Add a stable default ordering, preferably with a unique tie-breaker.",
                        ),
                    );
                }

                let mut filter_keys = HashSet::new();
                for key in &list.filter_keys {
                    if key.is_empty() || !filter_keys.insert(*key) {
                        messages.push(
                            CheckMessage::new(
                                CheckLevel::Warning,
                                "lahak.admin.W006",
                                format!(
                                    "admin model `{}` has an empty or duplicate filter key",
                                    meta.model_name
                                ),
                            )
                            .hint("Give each filter a non-empty, unique key."),
                        );
                    }
                }
            }
        }

        messages
    }
}

struct MigrationChecks;

#[async_trait]
impl Check for MigrationChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["migrations"]
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        if let Err(error) = validate_migrations(context.registrations) {
            return vec![CheckMessage::new(
                CheckLevel::Error,
                "lahak.migrations.E001",
                error.to_string(),
            )
            .hint("Fix invalid migration IDs, dependencies, cycles, or version collisions.")];
        }

        let Some(pool) = context.database else {
            return Vec::new();
        };

        match migration_status(pool, context.registrations).await {
            Ok(statuses) => {
                let pending = statuses
                    .into_iter()
                    .filter(|status| !status.applied)
                    .map(|status| format!("{}:{}", status.app_id, status.migration_id))
                    .collect::<Vec<_>>();
                if pending.is_empty() {
                    Vec::new()
                } else {
                    vec![CheckMessage::new(
                        CheckLevel::Warning,
                        "lahak.migrations.W001",
                        format!("{} pending migration(s)", pending.len()),
                    )
                    .hint(format!("Pending: {}", pending.join(", ")))]
                }
            }
            Err(error) => vec![CheckMessage::new(
                CheckLevel::Error,
                "lahak.migrations.E002",
                format!("could not inspect migration state: {error}"),
            )
            .hint("Check the migration table, checksums, and pending migration state.")],
        }
    }
}

struct DatabaseChecks;

#[async_trait]
impl Check for DatabaseChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["database"]
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        let Some(pool) = context.database else {
            return Vec::new();
        };

        match sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(pool)
            .await
        {
            Ok(_) => Vec::new(),
            Err(_) => vec![CheckMessage::new(
                CheckLevel::Error,
                "lahak.database.E001",
                "database connectivity check failed",
            )
            .hint("Check database host, credentials, TLS settings, and availability.")],
        }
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

        match settings.email.backend {
            EmailBackendKind::Console | EmailBackendKind::File | EmailBackendKind::Memory => {
                messages.push(
                    CheckMessage::new(
                        CheckLevel::Warning,
                        "lahak.config.W006",
                        format!(
                            "email.backend `{}` is not suitable for production",
                            settings.email.backend.as_str()
                        ),
                    )
                    .hint("Configure the SMTP backend or a provider backend in deployment."),
                );
            }
            EmailBackendKind::Disabled => {
                messages.push(
                    CheckMessage::new(
                        CheckLevel::Warning,
                        "lahak.config.W007",
                        "email.backend is disabled",
                    )
                    .hint("Enable email if the deployment uses registration or notifications."),
                );
            }
            EmailBackendKind::Smtp => {}
        }

        if settings.email.backend == EmailBackendKind::Smtp && settings.email.tls == EmailTls::None
        {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.config.W008",
                    "email.tls is `none` for the SMTP backend",
                )
                .hint("Use STARTTLS or implicit TLS in deployment."),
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
        } else if !settings.database.verify_tls {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.security.W004",
                    "database.verify_tls is false",
                )
                .hint("Verify the PostgreSQL certificate and hostname in deployment."),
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

        if settings.application.allowed_hosts.is_empty() {
            messages.push(
                CheckMessage::new(
                    CheckLevel::Warning,
                    "lahak.security.W007",
                    "application.allowed_hosts is empty",
                )
                .hint(
                    "Configure allowed_hosts or delegate Host validation to the reverse proxy and silence this check.",
                ),
            );
        }

        messages
    }
}

struct DeployAuthChecks;

#[async_trait]
impl Check for DeployAuthChecks {
    fn tags(&self) -> &'static [&'static str] {
        &["auth", "deploy"]
    }

    fn deploy_only(&self) -> bool {
        true
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        if context.settings.application.admin_url.trim().is_empty() {
            return Vec::new();
        }

        vec![CheckMessage::new(
            CheckLevel::Warning,
            "lahak.auth.W001",
            "admin login rate limiting is per process",
        )
        .hint("Enforce a rate limit at the reverse proxy as well, especially with multiple instances.")]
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
    database: Option<&PgPool>,
) -> Vec<CheckMessage> {
    let options = CheckOptions {
        deploy,
        tags,
        silenced: settings.checks.silenced.clone(),
    };
    let context = CheckContext {
        settings,
        registrations,
        database,
    };
    let registry = check_registry(registrations);
    registry.run(&context, &options).await
}

fn check_registry<'a>(registrations: &'a [AppRegistration]) -> CheckRegistry<'a> {
    let mut registry = CheckRegistry::new();
    registry.register(&CONFIG_CHECKS);
    registry.register(&SECURITY_CHECKS);
    registry.register(&ADMIN_CHECKS);
    registry.register(&MIGRATION_CHECKS);
    registry.register(&DATABASE_CHECKS);
    registry.register(&DEPLOY_CONFIG_CHECKS);
    registry.register(&DEPLOY_SECURITY_CHECKS);
    registry.register(&DEPLOY_AUTH_CHECKS);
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
        let database = if matches.get_flag("database") {
            match try_get_db_conn(&settings.database, ConnOpts::WithDB).await {
                Ok(pool) => Some(pool),
                Err(_) => {
                    print_messages(&[CheckMessage::new(
                        CheckLevel::Error,
                        "lahak.database.E001",
                        "database connection failed",
                    )
                    .hint("Check database host, credentials, TLS settings, and availability.")]);
                    std::process::exit(1);
                }
            }
        } else {
            None
        };
        let messages = run_checks(
            settings,
            registrations,
            matches.get_flag("deploy"),
            tags,
            database.as_ref(),
        )
        .await;
        print_messages(&messages);

        if fails_at(&messages, fail_level) {
            std::process::exit(1);
        }
    }
}

/// Build the `check` command definition.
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
            clap::Arg::new("database")
                .long("database")
                .action(clap::ArgAction::SetTrue)
                .help("Include database connectivity and pending-migration checks"),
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
    deploy: bool,
) -> Vec<CheckMessage> {
    run_checks(settings, registrations, deploy, Vec::new(), None).await
}

/// Print check messages to standard output.
pub fn print_check_messages(messages: &[CheckMessage]) {
    print_messages(messages);
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use lahak_core::admin::{AdminListSummary, AdminMeta, AdminModule};
    use lahak_core::configuration::Settings;
    use lahak_core::state::AppState;

    const FAKE_ADMIN_META: AdminMeta = AdminMeta::builder("post")
        .verbose_name("Post")
        .verbose_name_plural("Posts")
        .group_title("Content")
        .list_columns(&["id"])
        .build();

    struct FakeAdmin;

    impl AdminModule for FakeAdmin {
        fn metadata(&self) -> &'static AdminMeta {
            &FAKE_ADMIN_META
        }

        fn routes(&self) -> Router<AppState> {
            Router::new()
        }

        fn list_summary(&self) -> Option<AdminListSummary> {
            Some(AdminListSummary {
                per_page: 20,
                sortable_columns: &["id"],
                default_ordering: &["id"],
                filter_keys: Vec::new(),
                date_hierarchy: None,
                search_columns: &[],
            })
        }
    }

    async fn config_messages(settings: &Settings) -> Vec<CheckMessage> {
        let context = CheckContext {
            settings,
            registrations: &[],
            database: None,
        };
        ConfigChecks.run(&context).await
    }

    async fn security_messages(settings: &Settings) -> Vec<CheckMessage> {
        let context = CheckContext {
            settings,
            registrations: &[],
            database: None,
        };
        SecurityChecks.run(&context).await
    }

    async fn deploy_messages(settings: &Settings) -> Vec<CheckMessage> {
        let context = CheckContext {
            settings,
            registrations: &[],
            database: None,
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
    async fn invalid_email_configuration_is_an_error() {
        let mut settings = Settings::default();
        settings.email.backend = lahak_core::configuration::settings::EmailBackendKind::File;
        let messages = config_messages(&settings).await;
        assert!(messages
            .iter()
            .any(|message| message.id == "lahak.config.E003"));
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
    async fn admin_checks_accept_a_well_configured_module() {
        let settings = Settings::default();
        let registrations = vec![AppRegistration::new("blog", "/blog", Router::new())
            .with_model_permissions(["post"])
            .with_admin_module(FakeAdmin)];
        let context = CheckContext {
            settings: &settings,
            registrations: &registrations,
            database: None,
        };
        let messages = AdminChecks.run(&context).await;
        assert!(messages.is_empty(), "{messages:?}");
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
