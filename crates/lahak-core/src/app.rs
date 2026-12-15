//! Application registration contributions used during startup.

use std::sync::Arc;

use axum::Router;
use clap::Command;
use fluent_templates::Loader;
use sqlx::PgPool;
use thiserror::Error;

use super::admin::AdminModule;
use super::checks::Check;
use super::configuration::settings::Settings;
use super::extractors::TemplateMetaProvider;
use super::i18n::AppTranslationContext;
use super::migrations::AppMigration;
use super::state::AppState;
use super::static_assets::AppStaticAssets;
use super::urls::{validate_route_name, validate_route_path, RouteManifest};

/// The pieces an application contributes to the server.
///
/// Applications construct this value themselves. The host combines the
/// contributions while building the HTTP server and CLI.
///
/// `id` is the app's stable identifier. Keep it unchanged between releases:
/// other app resources (such as translation keys and migration IDs) can use it
/// as a namespace. It must be unique among the apps registered by a host.
///
/// # Example
///
/// ```ignore
/// AppRegistration::new("auth", "/auth", routes)
///     .with_model_permissions(["user"])
///     .with_admin_module(lahak_admin::crud::<UserAdmin>())
///     .with_cli(commands, handler)
///     .with_static_assets::<AuthAssets>()
///     .with_translations(&*AUTH_LOCALES)
///     .with_migrations(AUTH_MIGRATIONS)
/// ```
pub struct AppRegistration {
    pub(crate) id: String,
    pub(crate) url_root: String,
    pub(crate) routes: Router<AppState>,
    pub(crate) url_routes: RouteManifest,
    pub(crate) permissions: Vec<String>,
    pub(crate) cli_commands: Vec<Command>,
    pub(crate) cli_handler: Option<Arc<dyn CliCommandHandler>>,
    pub(crate) static_assets: Option<AppStaticAssets>,
    pub(crate) named_static_assets: Vec<(String, AppStaticAssets)>,
    pub(crate) translations: Option<&'static (dyn Loader + Send + Sync)>,
    pub(crate) migrations: Option<&'static [AppMigration]>,
    pub(crate) admin_modules: Vec<Box<dyn AdminModule>>,
    pub(crate) checks: Vec<Box<dyn Check>>,
    pub(crate) template_meta_providers: Vec<Arc<dyn TemplateMetaProvider>>,
}

impl AppRegistration {
    /// Create an app registration.
    ///
    /// `id` should be a stable, unique identifier such as `auth` or `blog`;
    /// `url_root` is the prefix under which the app's routes are mounted. Use
    /// an empty root to merge the app's routes at the top level.
    pub fn new(
        id: impl Into<String>,
        url_root: impl Into<String>,
        routes: Router<AppState>,
    ) -> Self {
        Self {
            id: id.into(),
            url_root: url_root.into(),
            routes,
            url_routes: RouteManifest::new(),
            permissions: vec![],
            cli_commands: vec![],
            cli_handler: None,
            static_assets: None,
            named_static_assets: Vec::new(),
            translations: None,
            migrations: None,
            admin_modules: vec![],
            checks: vec![],
            template_meta_providers: vec![],
        }
    }

    /// Return this app's stable identifier.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Return the URL prefix where this app's routes are mounted.
    pub fn url_root(&self) -> &str {
        &self.url_root
    }

    /// Return this app's named routes.
    ///
    /// Named routes are optional. Routes that are not named still dispatch
    /// normally; they simply cannot be reversed.
    pub fn url_routes(&self) -> &RouteManifest {
        &self.url_routes
    }

    /// Attach named routes to this app.
    ///
    /// Names are local to the app and are exposed as `{app-id}:{name}`. Paths
    /// use Axum's path syntax and are resolved relative to the app's
    /// [`url_root`](Self::url_root).
    pub fn with_url_routes(mut self, routes: RouteManifest) -> Self {
        self.url_routes = self.url_routes.merge(routes);
        self
    }

    /// Return this app's embedded static asset provider, if it has one.
    pub fn static_assets(&self) -> Option<&AppStaticAssets> {
        self.static_assets.as_ref()
    }

    /// Return static asset providers attached under explicit namespaces.
    pub fn named_static_assets(&self) -> &[(String, AppStaticAssets)] {
        &self.named_static_assets
    }

    /// Return the admin modules contributed by this app.
    pub fn admin_modules(&self) -> &[Box<dyn AdminModule>] {
        &self.admin_modules
    }

    /// Return the permissions contributed by this app.
    pub fn permissions(&self) -> &[String] {
        &self.permissions
    }

    /// Return the project checks contributed by this app.
    pub fn checks(&self) -> &[Box<dyn Check>] {
        &self.checks
    }

    /// Return the global template metadata providers contributed by this app.
    pub fn template_meta_providers(&self) -> &[Arc<dyn TemplateMetaProvider>] {
        &self.template_meta_providers
    }

    /// Contribute a global template metadata provider.
    ///
    /// Providers run for every request that extracts
    /// [`TemplateMeta`](crate::extractors::TemplateMeta), regardless of which
    /// app owns the route. Use a route layer instead when the data should only
    /// apply to this app's routes.
    pub fn with_template_meta_provider(
        mut self,
        provider: impl TemplateMetaProvider + 'static,
    ) -> Self {
        self.template_meta_providers.push(Arc::new(provider));
        self
    }

    /// Contribute a project check.
    pub fn with_check(mut self, check: impl Check + 'static) -> Self {
        self.checks.push(Box::new(check));
        self
    }

    /// Contribute an admin module to be mounted by the host.
    pub fn with_admin_module<M: AdminModule>(mut self, module: M) -> Self {
        self.admin_modules.push(Box::new(module));
        self
    }

    /// Set the permissions contributed by this app.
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

    /// Register CLI subcommands owned by this app and their command handler.
    ///
    /// Command names must be unique across registered apps and must not shadow
    /// a built-in Lahak command. These constraints are checked by
    /// [`validate_registrations`].
    pub fn with_cli(
        mut self,
        commands: Vec<Command>,
        handler: impl CliCommandHandler + 'static,
    ) -> Self {
        self.cli_commands = commands;
        self.cli_handler = Some(Arc::new(handler));
        self
    }

    /// Attach optional `RustEmbed` assets to this app.
    ///
    /// Files are served below `/static/<app-id>/`. Apps without static files
    /// simply omit this call.
    pub fn with_static_assets<T>(mut self) -> Self
    where
        T: rust_embed::RustEmbed + Clone + Send + Sync + 'static,
    {
        self.static_assets = Some(AppStaticAssets::from_embed::<T>());
        self
    }

    /// Attach optional `RustEmbed` assets under an explicit URL namespace.
    ///
    /// Files are served below `/static/<namespace>/`. This is intended for
    /// framework-owned assets that must not live under an app's own ID; regular
    /// apps should use [`with_static_assets`](Self::with_static_assets).
    pub fn with_static_assets_at<T>(mut self, namespace: impl Into<String>) -> Self
    where
        T: rust_embed::RustEmbed + Clone + Send + Sync + 'static,
    {
        self.named_static_assets
            .push((namespace.into(), AppStaticAssets::from_embed::<T>()));
        self
    }

    /// Attach this app's Fluent catalog.
    ///
    /// Message IDs are resolved in this app's catalog first, then in Lahak's
    /// global catalog. The stable app ID selects which catalog is active for
    /// the app's routes; it does not need to prefix Fluent message IDs.
    pub fn with_translations(mut self, translations: &'static (dyn Loader + Send + Sync)) -> Self {
        self.translations = Some(translations);
        self
    }

    /// Attach this app's schema migrations. Apps without database schema
    /// changes omit this call.
    pub fn with_migrations(mut self, migrations: &'static [AppMigration]) -> Self {
        self.migrations = Some(migrations);
        self
    }
}

/// Errors found when validating a host's registered apps.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AppRegistrationError {
    /// An app ID is empty.
    #[error("app ID must not be empty")]
    EmptyAppId,
    /// An app ID contains unsupported characters.
    #[error("app ID `{0}` may contain only ASCII letters, digits, hyphens, and underscores")]
    InvalidAppId(String),
    /// A static asset namespace is invalid.
    #[error("static asset namespace `{0}` may contain only ASCII letters, digits, hyphens, and underscores")]
    InvalidStaticAssetNamespace(String),
    /// Two registrations claim the same static asset namespace.
    #[error("duplicate static asset namespace `{0}`")]
    DuplicateStaticAssetNamespace(String),
    /// Two apps use the same ID.
    #[error("duplicate app ID `{0}`")]
    DuplicateAppId(String),
    /// An app ID is reserved by the framework.
    #[error("app ID `{0}` is reserved for framework routes")]
    ReservedAppId(String),
    /// A route name is invalid.
    #[error("invalid route name `{name}` in app `{app}`: {reason}")]
    InvalidRouteName {
        /// App that owns the route.
        app: String,
        /// Invalid route name.
        name: String,
        /// Reason the name is invalid.
        reason: String,
    },
    /// Two routes in one app use the same name.
    #[error("duplicate route name `{name}` in app `{app}`")]
    DuplicateRouteName {
        /// App that owns the routes.
        app: String,
        /// Duplicate route name.
        name: String,
    },
    /// A route path is invalid.
    #[error("invalid route path `{path}` in app `{app}`: {reason}")]
    InvalidRoutePath {
        /// App that owns the route.
        app: String,
        /// Invalid route path.
        path: String,
        /// Reason the path is invalid.
        reason: String,
    },
    /// Two apps register the same CLI command.
    #[error("CLI command `{command}` is registered by both `{first_app}` and `{second_app}`")]
    DuplicateCliCommand {
        /// Duplicate command name.
        command: String,
        /// First app that registered the command.
        first_app: String,
        /// Second app that registered the command.
        second_app: String,
    },
    /// An app uses a CLI command name reserved by the framework.
    #[error("app `{app}` uses reserved core CLI command name `{command}`")]
    ReservedCliCommand {
        /// App that registered the command.
        app: String,
        /// Reserved command name.
        command: String,
    },
    /// The host registers the same core command twice.
    #[error("core CLI command `{0}` is registered more than once")]
    DuplicateCoreCliCommand(String),
}

/// Validate app IDs and CLI command names across a host's registrations.
///
/// Call this once after assembling the host's registrations. IDs and app CLI
/// command names must be globally unique. Core command name conflicts are
/// checked when building the unified CLI command registry.
pub fn validate_registrations(
    registrations: &[AppRegistration],
) -> Result<(), AppRegistrationError> {
    let mut app_ids = std::collections::HashSet::new();
    let mut static_namespaces = std::collections::HashSet::new();
    let mut cli_commands = std::collections::HashMap::<&str, &str>::new();

    for app in registrations {
        if app.id.trim().is_empty() {
            return Err(AppRegistrationError::EmptyAppId);
        }
        if !app
            .id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
        {
            return Err(AppRegistrationError::InvalidAppId(app.id.clone()));
        }
        if matches!(app.id.as_str(), "admin" | "i18n") {
            return Err(AppRegistrationError::ReservedAppId(app.id.clone()));
        }
        if !app_ids.insert(app.id.as_str()) {
            return Err(AppRegistrationError::DuplicateAppId(app.id.clone()));
        }
        if !static_namespaces.insert(app.id.clone()) {
            return Err(AppRegistrationError::DuplicateStaticAssetNamespace(
                app.id.clone(),
            ));
        }

        for (namespace, _) in &app.named_static_assets {
            if namespace.trim().is_empty()
                || !namespace
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
            {
                return Err(AppRegistrationError::InvalidStaticAssetNamespace(
                    namespace.clone(),
                ));
            }
            if !static_namespaces.insert(namespace.clone()) {
                return Err(AppRegistrationError::DuplicateStaticAssetNamespace(
                    namespace.clone(),
                ));
            }
        }

        let mut route_names = std::collections::HashSet::new();
        for route in app.url_routes.routes() {
            validate_route_name(route.name()).map_err(|reason| {
                AppRegistrationError::InvalidRouteName {
                    app: app.id.clone(),
                    name: route.name().to_owned(),
                    reason,
                }
            })?;
            if !route_names.insert(route.name()) {
                return Err(AppRegistrationError::DuplicateRouteName {
                    app: app.id.clone(),
                    name: route.name().to_owned(),
                });
            }
            validate_route_path(route.path()).map_err(|reason| {
                AppRegistrationError::InvalidRoutePath {
                    app: app.id.clone(),
                    path: route.path().to_owned(),
                    reason,
                }
            })?;
        }

        for path in app.url_routes.unnamed_routes() {
            validate_route_path(path).map_err(|reason| AppRegistrationError::InvalidRoutePath {
                app: app.id.clone(),
                path: path.clone(),
                reason,
            })?;
        }

        for command in &app.cli_commands {
            let command_name = command.get_name();
            if let Some(first_app) = cli_commands.insert(command_name, app.id.as_str()) {
                return Err(AppRegistrationError::DuplicateCliCommand {
                    command: command_name.to_owned(),
                    first_app: first_app.to_owned(),
                    second_app: app.id.clone(),
                });
            }
        }
    }

    Ok(())
}

/// Trait for handling CLI commands from an app.
#[async_trait::async_trait]
pub trait CliCommandHandler: Send + Sync {
    /// Handle one of the app's CLI commands.
    async fn handle_command(
        &self,
        command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
    );
}

/// Handler interface for commands registered by the host rather than an app.
///
/// Host commands receive the app registrations as well as settings, which is
/// useful for commands such as migrations and static asset collection.
#[async_trait::async_trait]
pub trait HostCliCommandHandler: Send + Sync {
    /// Handle one of the host's CLI commands.
    async fn handle_command(
        &self,
        command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
        registrations: &[AppRegistration],
    );
}

enum CommandHandler {
    App(Arc<dyn CliCommandHandler>),
    Host(Arc<dyn HostCliCommandHandler>),
}

enum CommandOwner {
    App(String),
    Host,
}

struct RegisteredCliCommand {
    command: Command,
    handler: CommandHandler,
    owner: CommandOwner,
}

/// The unified set of CLI commands exposed by a host.
///
/// App commands are added from their `AppRegistration`s, while host commands
/// are registered directly. Parsing and dispatch both use this same registry.
#[derive(Default)]
pub struct CliCommandRegistry {
    commands: Vec<RegisteredCliCommand>,
}

impl CliCommandRegistry {
    /// Add the CLI commands contributed by registered apps.
    pub fn register_apps(
        &mut self,
        registrations: &[AppRegistration],
    ) -> Result<(), AppRegistrationError> {
        validate_registrations(registrations)?;

        for app in registrations {
            let Some(handler) = app.cli_handler.as_ref() else {
                continue;
            };
            for command in &app.cli_commands {
                self.commands.push(RegisteredCliCommand {
                    command: command.clone(),
                    handler: CommandHandler::App(Arc::clone(handler)),
                    owner: CommandOwner::App(app.id.clone()),
                });
            }
        }

        Ok(())
    }

    /// Register a host-owned command and its handler.
    pub fn register(&mut self, command: Command, handler: impl HostCliCommandHandler + 'static) {
        self.commands.push(RegisteredCliCommand {
            command,
            handler: CommandHandler::Host(Arc::new(handler)),
            owner: CommandOwner::Host,
        });
    }

    pub(crate) fn command_definitions(&self) -> impl Iterator<Item = &Command> {
        self.commands.iter().map(|registered| &registered.command)
    }

    pub(crate) fn validate(&self) -> Result<(), AppRegistrationError> {
        let mut names = std::collections::HashMap::<&str, &CommandOwner>::new();

        for registered in &self.commands {
            let name = registered.command.get_name();
            if let Some(first_owner) = names.insert(name, &registered.owner) {
                match (first_owner, &registered.owner) {
                    (CommandOwner::App(first_app), CommandOwner::App(second_app)) => {
                        return Err(AppRegistrationError::DuplicateCliCommand {
                            command: name.to_owned(),
                            first_app: first_app.clone(),
                            second_app: second_app.clone(),
                        });
                    }
                    (CommandOwner::App(app), CommandOwner::Host)
                    | (CommandOwner::Host, CommandOwner::App(app)) => {
                        return Err(AppRegistrationError::ReservedCliCommand {
                            app: app.clone(),
                            command: name.to_owned(),
                        });
                    }
                    (CommandOwner::Host, CommandOwner::Host) => {
                        return Err(AppRegistrationError::DuplicateCoreCliCommand(
                            name.to_owned(),
                        ));
                    }
                }
            }
        }

        Ok(())
    }

    /// Dispatch a parsed command to the handler that registered it.
    pub async fn dispatch(
        &self,
        command_name: &str,
        matches: &clap::ArgMatches,
        settings: &Settings,
        registrations: &[AppRegistration],
    ) -> bool {
        let Some(registered) = self
            .commands
            .iter()
            .find(|registered| registered.command.get_name() == command_name)
        else {
            return false;
        };

        match &registered.handler {
            CommandHandler::App(handler) => {
                handler
                    .handle_command(command_name, matches, settings)
                    .await;
            }
            CommandHandler::Host(handler) => {
                handler
                    .handle_command(command_name, matches, settings, registrations)
                    .await;
            }
        }

        true
    }
}

/// Merge every app's routes, nesting them below each app's URL root.
pub fn get_routes(registrations: &[AppRegistration]) -> Router<AppState> {
    registrations.iter().fold(Router::new(), |router, app| {
        let app_routes = app
            .routes
            .clone()
            .layer(axum::Extension(AppTranslationContext::new(
                app.id.clone(),
                app.translations,
            )));

        if app.url_root.is_empty() {
            router.merge(app_routes)
        } else {
            router.nest(&app.url_root, app_routes)
        }
    })
}

/// Insert any permissions contributed by registered apps that are not yet
/// present in the database.
pub async fn ensure_permissions(db_pool: PgPool, registrations: &[AppRegistration]) {
    let permissions: Vec<String> = registrations
        .iter()
        .flat_map(|app| app.permissions.iter().cloned())
        .collect();
    tracing::info!("Ensuring {} permissions", permissions.len());

    let result = sqlx::query(
        r#"INSERT INTO lahak_permissions (name)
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

#[cfg(test)]
mod tests {
    use axum::Router;
    use clap::Command;

    use super::{validate_registrations, AppRegistration, AppRegistrationError, CliCommandHandler};
    use crate::urls::{RouteManifest, UrlArgs, UrlRegistry};
    use crate::{configuration::settings::Settings, state::AppState};

    struct NoopHandler;

    #[async_trait::async_trait]
    impl CliCommandHandler for NoopHandler {
        async fn handle_command(
            &self,
            _command_name: &str,
            _matches: &clap::ArgMatches,
            _settings: &Settings,
        ) {
        }
    }

    fn registration(id: &str) -> AppRegistration {
        AppRegistration::new(id, "", Router::<AppState>::new())
    }

    #[test]
    fn model_permissions_can_be_extended_and_reduced() {
        let registration = registration("auth")
            .with_model_permissions(["user"])
            .with_additional_permissions(["user.export"])
            .without_permissions(["user_delete"]);

        assert_eq!(
            registration.permissions,
            ["user_add", "user_change", "user_view", "user.export"]
        );
    }

    #[test]
    fn registration_exposes_stable_id_and_url_root() {
        let registration = AppRegistration::new("blog", "/blog", Router::<AppState>::new());

        assert_eq!(registration.id(), "blog");
        assert_eq!(registration.url_root(), "/blog");
    }

    #[test]
    fn registration_validation_rejects_empty_and_duplicate_ids() {
        assert_eq!(
            validate_registrations(&[registration(" ")]),
            Err(AppRegistrationError::EmptyAppId)
        );
        assert_eq!(
            validate_registrations(&[registration("team blog")]),
            Err(AppRegistrationError::InvalidAppId("team blog".to_owned()))
        );
        assert_eq!(
            validate_registrations(&[registration("blog"), registration("blog")]),
            Err(AppRegistrationError::DuplicateAppId("blog".to_owned()))
        );
    }

    #[test]
    fn registration_validation_rejects_duplicate_app_cli_commands() {
        let first = registration("app-one").with_cli(vec![Command::new("export")], NoopHandler);
        let second = registration("app-two").with_cli(vec![Command::new("export")], NoopHandler);
        assert_eq!(
            validate_registrations(&[first, second]),
            Err(AppRegistrationError::DuplicateCliCommand {
                command: "export".to_owned(),
                first_app: "app-one".to_owned(),
                second_app: "app-two".to_owned(),
            })
        );
    }

    #[test]
    fn registration_validation_accepts_named_and_unnamed_routes() {
        let named =
            registration("blog").with_url_routes(RouteManifest::new().route("post_list", "/posts"));
        assert_eq!(validate_registrations(&[named]), Ok(()));
        assert_eq!(
            validate_registrations(&[registration("blog")]),
            Ok(()),
            "apps with no manifest are still valid"
        );
    }

    #[test]
    fn registration_validation_rejects_bad_route_names_and_paths() {
        let duplicate = registration("blog").with_url_routes(
            RouteManifest::new()
                .route("post", "/posts")
                .route("post", "/other"),
        );
        assert_eq!(
            validate_registrations(&[duplicate]),
            Err(AppRegistrationError::DuplicateRouteName {
                app: "blog".to_owned(),
                name: "post".to_owned(),
            })
        );

        let namespaced =
            registration("blog").with_url_routes(RouteManifest::new().route("blog:post", "/posts"));
        assert!(matches!(
            validate_registrations(&[namespaced]),
            Err(AppRegistrationError::InvalidRouteName { .. })
        ));

        let relative =
            registration("blog").with_url_routes(RouteManifest::new().route("post", "posts"));
        assert!(matches!(
            validate_registrations(&[relative]),
            Err(AppRegistrationError::InvalidRoutePath { .. })
        ));

        let relative_unnamed =
            registration("blog").with_url_routes(RouteManifest::new().unnamed("health"));
        assert!(matches!(
            validate_registrations(&[relative_unnamed]),
            Err(AppRegistrationError::InvalidRoutePath { .. })
        ));
    }

    #[test]
    fn registration_validation_rejects_reserved_app_ids() {
        assert_eq!(
            validate_registrations(&[registration("admin")]),
            Err(AppRegistrationError::ReservedAppId("admin".to_owned()))
        );
        assert_eq!(
            validate_registrations(&[registration("i18n")]),
            Err(AppRegistrationError::ReservedAppId("i18n".to_owned()))
        );
    }

    #[test]
    fn registration_validation_checks_named_static_asset_namespaces() {
        use crate::static_assets::CoreAssets;

        let invalid = registration("blog").with_static_assets_at::<CoreAssets>("bad/namespace");
        assert_eq!(
            validate_registrations(&[invalid]),
            Err(AppRegistrationError::InvalidStaticAssetNamespace(
                "bad/namespace".to_owned()
            ))
        );

        let duplicate = registration("blog")
            .with_static_assets_at::<CoreAssets>("shared")
            .with_static_assets_at::<CoreAssets>("shared");
        assert_eq!(
            validate_registrations(&[duplicate]),
            Err(AppRegistrationError::DuplicateStaticAssetNamespace(
                "shared".to_owned()
            ))
        );

        let shadows_app = registration("blog").with_static_assets_at::<CoreAssets>("other");
        let other = registration("other");
        assert_eq!(
            validate_registrations(&[shadows_app, other]),
            Err(AppRegistrationError::DuplicateStaticAssetNamespace(
                "other".to_owned()
            ))
        );
    }

    #[test]
    fn registry_prefixes_app_names_and_url_roots() {
        let registration = registration("blog")
            .with_url_routes(RouteManifest::new().route("post_detail", "/posts/{post_id}"));
        let mut registration = registration;
        registration.url_root = "/blog".to_owned();

        let registry = UrlRegistry::from_registrations(&[registration]).unwrap();
        assert_eq!(
            registry
                .reverse("blog:post_detail", UrlArgs::new().insert("post_id", 7))
                .unwrap()
                .as_str(),
            "/blog/posts/7"
        );
    }
}
