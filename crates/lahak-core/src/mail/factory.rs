use std::sync::Arc;

use crate::configuration::settings::{EmailBackendKind, EmailSettings};

use super::{
    ConsoleBackend, DisabledBackend, EmailAddress, EmailBackend, EmailError, FileBackend, Mailer,
    Mailers, MemoryBackend, SmtpBackend,
};

/// Build the configured default mailer.
pub fn build_mailers(settings: &EmailSettings) -> Result<Mailers, EmailError> {
    let from = EmailAddress::parse(&settings.from)?;

    let backend: Arc<dyn EmailBackend> = match settings.backend {
        EmailBackendKind::Console => Arc::new(ConsoleBackend),
        EmailBackendKind::Disabled => Arc::new(DisabledBackend),
        EmailBackendKind::Memory => Arc::new(MemoryBackend::new()),
        EmailBackendKind::File => {
            let path = settings.file_path.as_ref().ok_or_else(|| {
                EmailError::Configuration(
                    "email.file_path is required for the file backend".to_owned(),
                )
            })?;
            Arc::new(FileBackend::new(path)?)
        }
        EmailBackendKind::Smtp => Arc::new(SmtpBackend::from_settings(settings)?),
    };

    Ok(Mailers::new(Mailer::new("default", backend, from)))
}

#[cfg(test)]
mod tests {
    use super::build_mailers;
    use crate::configuration::settings::{EmailBackendKind, EmailSettings};

    #[test]
    fn builds_console_backend_by_default() {
        let settings = EmailSettings::default();
        let mailers = build_mailers(&settings).unwrap();

        assert_eq!(mailers.default().alias(), "default");
        assert_eq!(mailers.default().backend().name(), "console");
    }

    #[test]
    fn file_backend_requires_a_path() {
        let settings = EmailSettings {
            backend: EmailBackendKind::File,
            ..EmailSettings::default()
        };

        assert!(build_mailers(&settings).is_err());
    }

    #[test]
    fn file_backend_creates_the_target_directory() {
        let path = std::env::temp_dir().join(format!("lahak-email-test-{}", uuid::Uuid::new_v4()));
        let settings = EmailSettings {
            backend: EmailBackendKind::File,
            file_path: Some(path.clone()),
            ..EmailSettings::default()
        };

        let mailers = build_mailers(&settings).unwrap();
        assert_eq!(mailers.default().backend().name(), "file");
        assert!(path.is_dir());

        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn disabled_backend_is_explicit() {
        let settings = EmailSettings {
            backend: EmailBackendKind::Disabled,
            ..EmailSettings::default()
        };
        let mailers = build_mailers(&settings).unwrap();

        assert_eq!(mailers.default().backend().name(), "disabled");
    }
}
