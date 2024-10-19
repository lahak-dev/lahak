use std::collections::HashMap;
use std::sync::Arc;

use askama::Template;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;

use crate::auth::backend::AuthSession;
use crate::fluent_args;

use super::extractors::TemplateMeta;
use super::state::AppState;

// TODO: Break this into a module dir with sub modules

#[async_trait::async_trait]
pub trait AdminModel: Send + Sync + 'static {
    /// The title to display in the admin site. Will be translated with fluent
    fn get_title(&self) -> &'static str;

    /// The model name (will be used in URLs, created permission, etc)
    fn get_model_name(&self) -> &'static str;

    /// The group title to display in the admin site.
    /// Models with the same group title will be grouped together.
    /// The group title will be translated with fluent.
    fn get_group_title(&self) -> &'static str;

    async fn list(&self, meta: TemplateMeta, auth_session: AuthSession) -> Response {
        format!("List {}", self.get_model_name()).into_response()
    }

    fn get_routes(self: Arc<Self>) -> Router<AppState> {
        Router::new().route(
            "/",
            get(move |meta: TemplateMeta, auth_session: AuthSession| {
                let admin_model = Arc::clone(&self);
                async move { admin_model.list(meta, auth_session).await }
            }),
        )
    }
}

#[derive(Template)]
#[template(path = "admin/index.html")]
struct AdminIndexTemplate {
    meta: TemplateMeta,
    grouped_admins: HashMap<&'static str, Vec<Arc<dyn AdminModel>>>,
}

/// The admin index page
pub async fn admin_index(meta: TemplateMeta, State(state): State<AppState>) -> Response {
    let apps = state.registry.apps.lock();
    if apps.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let apps = apps.unwrap();
    let admins: Vec<_> = apps
        .iter()
        .flat_map(|app| app.app.get_admin_models())
        .collect();
    let mut grouped_admins: HashMap<&str, Vec<Arc<dyn AdminModel>>> = HashMap::new();

    for admin in &admins {
        grouped_admins
            .entry(admin.get_group_title())
            .or_default()
            .push(admin.clone());
    }

    let template = AdminIndexTemplate {
        meta,
        grouped_admins,
    };
    template.into_response()
}

/// Use for inistal predicate for admin connection
pub async fn can_connect_to_admin(auth_sesssion: AuthSession) -> bool {
    if let Some(user) = auth_sesssion.user {
        return user.is_superuser || user.is_admin;
    }
    false
}
