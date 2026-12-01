use std::io::{self, Write};

use crate::configuration::settings::Settings;

/// Runs the `dump-config` cli command
pub fn dump_config(configuration: &Settings) {
    let mut stdout = io::stdout().lock();
    let config_for_display = redacted(configuration);
    let formatted = toml::to_string_pretty(&config_for_display)
        .expect("Could not serialize configuration to toml");
    stdout
        .write_all(formatted.as_bytes())
        .expect("Could not write configuration to stdout");
}

fn redacted(configuration: &Settings) -> Settings {
    let mut config_for_display = configuration.clone();
    config_for_display.database.password = String::from("********");
    config_for_display.application.secret_key = config_for_display
        .application
        .secret_key
        .as_ref()
        .map(|_| String::from("********"));
    config_for_display.application.secret_key_fallbacks = config_for_display
        .application
        .secret_key_fallbacks
        .iter()
        .map(|_| String::from("********"))
        .collect();
    config_for_display.email.password = String::from("********");
    config_for_display
}

#[cfg(test)]
mod tests {
    use super::redacted;
    use crate::configuration::Settings;

    #[test]
    fn secrets_are_redacted() {
        let mut settings = Settings::default();
        settings.database.password = "db-password".to_owned();
        settings.application.secret_key = Some("application-secret".to_owned());
        settings.application.secret_key_fallbacks = vec!["fallback-secret".to_owned()];
        settings.email.password = "smtp-password".to_owned();

        let display = redacted(&settings);

        assert_eq!(display.database.password, "********");
        assert_eq!(display.application.secret_key.as_deref(), Some("********"));
        assert_eq!(
            display.application.secret_key_fallbacks,
            ["********".to_owned()]
        );
        assert_eq!(display.email.password, "********");
    }
}
