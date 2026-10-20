//! Application registration contributions used during startup.

use std::sync::Arc;

use axum::Router;
use clap::Command;
use sqlx::PgPool;

use super::configuration::settings::Settings;
use super::state::AppState;

/// The pieces an application contributes to the server.
///
/// Applications construct this value themselves. The core only combines the
/// contributions while building the HTTP server and CLI.
pub struct AppRegistration {
    pub(crate) url_root: String,
    pub(crate) routes: Router<AppState>,
    pub(crate) permissions: Vec<String>,
    pub(crate) cli_commands: Vec<Command>,
    pub(crate) cli_handler: Option<Arc<dyn CliCommandHandler>>,
}

impl AppRegistration {
    pub fn new(url_root: impl Into<String>, routes: Router<AppState>) -> Self {
        Self {
            url_root: url_root.into(),
            routes,
            permissions: vec![],
            cli_commands: vec![],
            cli_handler: None,
        }
    }

    pub fn with_permissions(
        mut self,
        permissions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.permissions = permissions.into_iter().map(Into::into).collect();
        self
    }

    /// Add the standard add/change/delete/view permissions for each model.
    pub fn with_model_permissions(
        mut self,
        model_names: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Self {
        self.permissions = model_names
            .into_iter()
            .flat_map(|model_name| {
                let model_name = model_name.as_ref();
                [
                    format!("{model_name}_add"),
                    format!("{model_name}_change"),
                    format!("{model_name}_delete"),
                    format!("{model_name}_view"),
                ]
            })
            .collect();
        self
    }

    /// Add permissions in addition to the permissions already configured.
    pub fn with_additional_permissions(
        mut self,
        permissions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.permissions
            .extend(permissions.into_iter().map(Into::into));
        self
    }

    /// Remove permissions from the permissions already configured.
    pub fn without_permissions(
        mut self,
        permissions: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Self {
        let permissions: Vec<String> = permissions
            .into_iter()
            .map(|permission| permission.as_ref().to_owned())
            .collect();
        self.permissions
            .retain(|permission| !permissions.iter().any(|removed| removed == permission));
        self
    }

    pub fn with_cli(
        mut self,
        commands: Vec<Command>,
        handler: impl CliCommandHandler + 'static,
    ) -> Self {
        self.cli_commands = commands;
        self.cli_handler = Some(Arc::new(handler));
        self
    }
}

/// Trait for handling CLI commands from an app.
#[async_trait::async_trait]
pub trait CliCommandHandler: Send + Sync {
    async fn handle_command(
        &self,
        command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
    );
}

pub fn get_routes(registrations: &[AppRegistration]) -> Router<AppState> {
    registrations.iter().fold(Router::new(), |router, app| {
        if app.url_root.is_empty() {
            router.merge(app.routes.clone())
        } else {
            router.nest(&app.url_root, app.routes.clone())
        }
    })
}

pub async fn ensure_permissions(db_pool: PgPool, registrations: &[AppRegistration]) {
    let permissions: Vec<String> = registrations
        .iter()
        .flat_map(|app| app.permissions.iter().cloned())
        .collect();
    tracing::info!("Ensuring {} permissions", permissions.len());

    let result = sqlx::query(
        r#"INSERT INTO permissions (name)
            SELECT * from UNNEST ($1::text[])
          ON CONFLICT (name) DO NOTHING"#,
    )
    .bind(&permissions)
    .execute(&db_pool)
    .await;
    if let Ok(res) = result {
        tracing::info!("{} new Permissions inserted", res.rows_affected());
    } else {
        tracing::error!("Failed to insert permissions: {:?}", result);
    }
}

pub fn get_cli_commands(registrations: &[AppRegistration]) -> Vec<Command> {
    registrations
        .iter()
        .flat_map(|app| app.cli_commands.clone())
        .collect()
}

pub async fn handle_cli_command(
    command_name: &str,
    matches: &clap::ArgMatches,
    settings: &Settings,
    registrations: &[AppRegistration],
) -> bool {
    for app in registrations {
        if app
            .cli_commands
            .iter()
            .any(|command| command.get_name() == command_name)
        {
            if let Some(handler) = &app.cli_handler {
                handler
                    .handle_command(command_name, matches, settings)
                    .await;
                return true;
            }
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use axum::Router;

    use super::AppRegistration;

    #[test]
    fn model_permissions_can_be_extended_and_reduced() {
        let registration = AppRegistration::new("", Router::new())
            .with_model_permissions(["user"])
            .with_additional_permissions(["user.export"])
            .without_permissions(["user_delete"]);

        assert_eq!(
            registration.permissions,
            ["user_add", "user_change", "user_view", "user.export"]
        );
    }
}
