//! Extensible project checks and deployment validation.

use std::fmt;

use async_trait::async_trait;
use sqlx::PgPool;

use crate::app::AppRegistration;
use crate::configuration::Settings;

/// Severity of a check message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckLevel {
    /// Diagnostic detail.
    Debug,
    /// Informational finding.
    Info,
    /// Something that should be fixed.
    Warning,
    /// A configuration or security error.
    Error,
    /// A condition that must block deployment.
    Critical,
}

impl CheckLevel {
    /// Parse a user-provided level name.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "debug" => Some(Self::Debug),
            "info" => Some(Self::Info),
            "warning" | "warn" => Some(Self::Warning),
            "error" => Some(Self::Error),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }

    /// Stable label used in command output.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
            Self::Critical => "CRITICAL",
        }
    }
}

impl fmt::Display for CheckLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// One reportable result from a project check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckMessage {
    /// Severity of the finding.
    pub level: CheckLevel,
    /// Stable check identifier.
    pub id: &'static str,
    /// Human-readable finding.
    pub message: String,
    /// Suggested fix.
    pub hint: Option<String>,
    /// Additional context, such as the offending value.
    pub context: Option<String>,
}

impl CheckMessage {
    /// Create a finding.
    pub fn new(level: CheckLevel, id: &'static str, message: impl Into<String>) -> Self {
        Self {
            level,
            id,
            message: message.into(),
            hint: None,
            context: None,
        }
    }

    /// Attach a suggested fix.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Attach additional context.
    pub fn context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }
}

/// Context available to checks.
pub struct CheckContext<'a> {
    /// Loaded application settings.
    pub settings: &'a Settings,
    /// Registered apps.
    pub registrations: &'a [AppRegistration],
    /// Present only when the user opted into database checks with `--database`.
    pub database: Option<&'a PgPool>,
}

/// A static or app-provided project check.
#[async_trait]
pub trait Check: Send + Sync {
    /// Tags used by `check --tag`.
    fn tags(&self) -> &'static [&'static str];

    /// Whether this check is only relevant for a deployment (`--deploy`).
    fn deploy_only(&self) -> bool {
        false
    }

    /// Run the check and return any findings.
    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage>;
}

/// Options controlling which checks run.
#[derive(Clone, Debug, Default)]
pub struct CheckOptions {
    /// Include checks marked `deploy_only`.
    pub deploy: bool,
    /// Restrict to checks with at least one of these tags. Empty means all.
    pub tags: Vec<String>,
    /// Suppress messages with these check IDs.
    pub silenced: Vec<String>,
}

/// A collection of checks that can be run together.
pub struct CheckRegistry<'a> {
    checks: Vec<&'a dyn Check>,
}

impl<'a> CheckRegistry<'a> {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self { checks: Vec::new() }
    }

    /// Add a check to the registry.
    pub fn register(&mut self, check: &'a dyn Check) {
        self.checks.push(check);
    }

    /// Return all tags exposed by registered checks, sorted and deduplicated.
    pub fn tags(&self) -> Vec<&'static str> {
        let mut tags = self
            .checks
            .iter()
            .flat_map(|check| check.tags().iter().copied())
            .collect::<Vec<_>>();
        tags.sort_unstable();
        tags.dedup();
        tags
    }

    /// Run all selected checks and return non-silenced messages.
    pub async fn run(
        &self,
        context: &CheckContext<'_>,
        options: &CheckOptions,
    ) -> Vec<CheckMessage> {
        let mut messages = Vec::new();
        for check in &self.checks {
            if check.deploy_only() && !options.deploy {
                continue;
            }
            if !options.tags.is_empty()
                && !check
                    .tags()
                    .iter()
                    .any(|tag| options.tags.iter().any(|selected| selected == tag))
            {
                continue;
            }

            for message in check.run(context).await {
                if options
                    .silenced
                    .iter()
                    .any(|silenced| silenced == message.id)
                {
                    continue;
                }
                messages.push(message);
            }
        }
        messages
    }
}

impl<'a> Default for CheckRegistry<'a> {
    fn default() -> Self {
        Self::new()
    }
}

/// Return whether any message reaches the failure threshold.
pub fn fails_at(messages: &[CheckMessage], fail_level: CheckLevel) -> bool {
    messages.iter().any(|message| message.level >= fail_level)
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use super::*;
    use crate::configuration::Settings;

    struct TestCheck {
        tags: &'static [&'static str],
        deploy_only: bool,
        message: &'static str,
    }

    #[async_trait]
    impl Check for TestCheck {
        fn tags(&self) -> &'static [&'static str] {
            self.tags
        }

        fn deploy_only(&self) -> bool {
            self.deploy_only
        }

        async fn run(&self, _context: &CheckContext<'_>) -> Vec<CheckMessage> {
            vec![CheckMessage::new(
                CheckLevel::Warning,
                "test.W001",
                self.message,
            )]
        }
    }

    #[test]
    fn levels_are_ordered_and_parseable() {
        assert!(CheckLevel::Debug < CheckLevel::Info);
        assert!(CheckLevel::Warning < CheckLevel::Error);
        assert_eq!(CheckLevel::parse("warn"), Some(CheckLevel::Warning));
        assert_eq!(CheckLevel::parse("bogus"), None);
    }

    #[test]
    fn fail_threshold_uses_level_order() {
        let warning = CheckMessage::new(CheckLevel::Warning, "test.W001", "warning");
        let error = CheckMessage::new(CheckLevel::Error, "test.E001", "error");
        assert!(!fails_at(std::slice::from_ref(&warning), CheckLevel::Error));
        assert!(fails_at(&[error], CheckLevel::Error));
    }

    #[tokio::test]
    async fn registry_filters_by_tag_deploy_and_silence() {
        let normal = TestCheck {
            tags: &["config"],
            deploy_only: false,
            message: "normal",
        };
        let deploy = TestCheck {
            tags: &["security"],
            deploy_only: true,
            message: "deploy",
        };
        let silenced = TestCheck {
            tags: &["config"],
            deploy_only: false,
            message: "silenced",
        };
        let settings = Settings::default();
        let registrations = [];
        let context = CheckContext {
            settings: &settings,
            registrations: &registrations,
            database: None,
        };

        let mut registry = CheckRegistry::new();
        registry.register(&normal);
        registry.register(&deploy);
        registry.register(&silenced);

        let messages = registry
            .run(
                &context,
                &CheckOptions {
                    deploy: false,
                    tags: vec!["config".to_owned()],
                    silenced: vec!["test.W001".to_owned()],
                },
            )
            .await;
        assert!(messages.is_empty());

        let messages = registry
            .run(
                &context,
                &CheckOptions {
                    deploy: true,
                    tags: vec!["security".to_owned()],
                    silenced: Vec::new(),
                },
            )
            .await;
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].message, "deploy");
    }
}
