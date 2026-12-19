use std::io;
use std::process::{ExitStatus, Stdio};

use crate::configuration::settings::DatabaseSettings;

/// Errors that can occur while launching the database shell.
#[derive(Debug, thiserror::Error)]
pub enum DbshellError {
    /// The `psql` process could not be started.
    #[error("could not launch `psql`: {0}")]
    Launch(#[source] io::Error),
}

/// Open an interactive `psql` session using the configured database settings.
///
/// Extra arguments are passed to `psql` after the connection parameters.
pub async fn run(
    settings: &DatabaseSettings,
    extra_args: &[String],
) -> Result<ExitStatus, DbshellError> {
    let mut command = build_command(settings, extra_args);
    command.status().await.map_err(DbshellError::Launch)
}

fn build_command(settings: &DatabaseSettings, extra_args: &[String]) -> tokio::process::Command {
    let mut command = tokio::process::Command::new("psql");
    command
        .arg("-U")
        .arg(&settings.username)
        .arg("-h")
        .arg(&settings.host)
        .arg("-p")
        .arg(settings.port.to_string())
        .arg(&settings.database_name)
        .args(extra_args)
        .env("PGSSLMODE", ssl_mode(settings))
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    if !settings.password.is_empty() {
        command.env("PGPASSWORD", &settings.password);
    }

    command
}

fn ssl_mode(settings: &DatabaseSettings) -> &'static str {
    if settings.verify_tls {
        "verify-full"
    } else if settings.require_tls {
        "require"
    } else {
        "prefer"
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::build_command;
    use crate::configuration::settings::DatabaseSettings;

    fn env_value<'a>(command: &'a std::process::Command, key: &str) -> Option<&'a OsStr> {
        command
            .get_envs()
            .find(|(name, _)| *name == OsStr::new(key))
            .and_then(|(_, value)| value)
    }

    #[test]
    fn builds_connection_arguments_and_passes_extra_arguments() {
        let settings = DatabaseSettings {
            username: "app".to_owned(),
            password: "secret".to_owned(),
            host: "db.example.com".to_owned(),
            port: 5433,
            database_name: "site".to_owned(),
            ..DatabaseSettings::default()
        };

        let command = build_command(&settings, &["-c".to_owned(), "select 1".to_owned()]);
        let command = command.as_std();
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();

        assert_eq!(command.get_program().to_string_lossy(), "psql");
        assert_eq!(
            args,
            [
                "-U",
                "app",
                "-h",
                "db.example.com",
                "-p",
                "5433",
                "site",
                "-c",
                "select 1",
            ]
        );
    }

    #[test]
    fn password_is_passed_through_the_environment_only_when_configured() {
        let with_password = DatabaseSettings {
            password: "secret".to_owned(),
            ..DatabaseSettings::default()
        };
        let command = build_command(&with_password, &[]);
        assert_eq!(
            env_value(command.as_std(), "PGPASSWORD"),
            Some(OsStr::new("secret"))
        );

        let without_password = DatabaseSettings {
            password: String::new(),
            ..DatabaseSettings::default()
        };
        let command = build_command(&without_password, &[]);
        assert_eq!(env_value(command.as_std(), "PGPASSWORD"), None);
    }

    #[test]
    fn ssl_mode_matches_the_database_settings() {
        let command = build_command(&DatabaseSettings::default(), &[]);
        assert_eq!(
            env_value(command.as_std(), "PGSSLMODE"),
            Some(OsStr::new("prefer"))
        );

        let required = DatabaseSettings {
            require_tls: true,
            ..DatabaseSettings::default()
        };
        let command = build_command(&required, &[]);
        assert_eq!(
            env_value(command.as_std(), "PGSSLMODE"),
            Some(OsStr::new("require"))
        );

        let verified = DatabaseSettings {
            require_tls: true,
            verify_tls: true,
            ..DatabaseSettings::default()
        };
        let command = build_command(&verified, &[]);
        assert_eq!(
            env_value(command.as_std(), "PGSSLMODE"),
            Some(OsStr::new("verify-full"))
        );
    }
}
