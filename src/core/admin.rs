use std::collections::HashMap;
use std::sync::Arc;

use askama::Template;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use deadpool_postgres::Pool;

use crate::auth::backend::AuthSession;
use crate::auth::models::Permission;
use crate::fluent_args;

use super::extractors::TemplateMeta;
use super::state::AppState;

// TODO: Break this into a module dir with sub modules
#[derive(Debug)]
pub enum AdminAccessPerm {
    Any,
    Add,
    Change,
    Delete,
    View,
}

#[async_trait::async_trait]
pub trait AdminModel: Send + Sync + 'static {
    /// The title to display in the admin site. Will be translated with fluent
    fn get_verbose_name_plural(&self) -> &'static str;

    /// The title to display in the admin site. Will be translated with fluent
    fn get_verbose_name(&self) -> &'static str;

    /// The model name (will be used in URLs, created permission, etc)
    fn get_model_name(&self) -> &'static str;

    /// The group title to display in the admin site.
    /// Models with the same group title will be grouped together.
    /// The group title will be translated with fluent.
    fn get_group_title(&self) -> &'static str;

    async fn has_access_perm(
        &self,
        auth_session: &AuthSession,
        pool: &Pool,
        perm: AdminAccessPerm,
    ) -> bool {
        let user = auth_session.user.as_ref();
        if user.is_none() {
            return false;
        }
        let user = user.unwrap();
        if user.is_superuser {
            return true;
        }
        if !user.is_admin {
            return false;
        }
        let model_name = self.get_model_name();
        let perm_check_result = match perm {
            AdminAccessPerm::Any => user.has_any_model_perm(pool, model_name).await,
            AdminAccessPerm::Add => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_add")))
                    .await
            }
            AdminAccessPerm::Change => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_change")))
                    .await
            }
            AdminAccessPerm::Delete => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_delete")))
                    .await
            }
            AdminAccessPerm::View => {
                user.has_perm(pool, &Permission::from(format!("{model_name}_view")))
                    .await
            }
        };
        perm_check_result.unwrap_or(false)
    }

    /// Wraps the model's list page, checking permissions
    async fn list_wrapper(
        &self,
        state: AppState,
        meta: TemplateMeta,
        auth_session: AuthSession,
    ) -> Response {
        if !self
            .has_access_perm(&auth_session, &state.db_pool, AdminAccessPerm::Any)
            .await
        {
            return StatusCode::FORBIDDEN.into_response();
        }
        self.list(state, meta, auth_session).await
    }

    async fn list(
        &self,
        state: AppState,
        meta: TemplateMeta,
        auth_session: AuthSession,
    ) -> Response {
        let admin_models = state.registry.admin_models.lock();
        if admin_models.is_err() {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let admin_models = admin_models.unwrap();
        let admin_model = admin_models.get(self.get_model_name());
        if admin_model.is_none() {
            return StatusCode::NOT_FOUND.into_response();
        }
        let admin_model = admin_model.unwrap();

        AdminModelIndexTemplate {
            meta,
            admin_url: state.settings.application.admin_url,
            admin_model,
        }
        .into_response()
    }

    fn get_routes(self: Arc<Self>) -> Router<AppState> {
        Router::new().route(
            "/",
            get(
                move |State(state): State<AppState>,
                      meta: TemplateMeta,
                      auth_session: AuthSession| {
                    let admin_model = Arc::clone(&self);
                    async move { admin_model.list_wrapper(state, meta, auth_session).await }
                },
            ),
        )
    }
}

#[derive(Template)]
#[template(path = "admin/model_index.html")]
struct AdminModelIndexTemplate<'a> {
    meta: TemplateMeta,
    admin_url: String,
    admin_model: &'a Arc<dyn AdminModel>,
}

#[derive(Template)]
#[template(path = "admin/index.html")]
struct AdminIndexTemplate {
    meta: TemplateMeta,
    grouped_admins: HashMap<&'static str, Vec<Arc<dyn AdminModel>>>,
    admin_url: String,
}

/// The admin index page
#[axum::debug_handler]
pub async fn admin_index(
    State(state): State<AppState>,
    meta: TemplateMeta,
    auth_session: AuthSession,
) -> Response {
    let admins: Vec<_> = {
        let admin_models = state.registry.admin_models.lock();
        if admin_models.is_err() {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        let admin_models = admin_models.unwrap();
        admin_models.values().cloned().collect()
    };
    let mut grouped_admins: HashMap<&str, Vec<Arc<dyn AdminModel>>> = HashMap::new();

    for admin in &admins {
        if admin
            .has_access_perm(&auth_session, &state.db_pool, AdminAccessPerm::Any)
            .await
        {
            grouped_admins
                .entry(admin.get_group_title())
                .or_default()
                .push(admin.clone());
        }
    }

    let template = AdminIndexTemplate {
        meta,
        grouped_admins,
        admin_url: state.settings.application.admin_url,
    };
    template.into_response()
}

/// Used as the initial predicate for admin connection
pub async fn can_connect_to_admin(auth_sesssion: AuthSession) -> bool {
    if let Some(user) = auth_sesssion.user {
        return user.is_superuser || user.is_admin;
    }
    false
}
