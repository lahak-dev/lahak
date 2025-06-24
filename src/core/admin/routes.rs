//! Common routes used for the admin site
use std::collections::HashMap;
use std::sync::Arc;

use askama::Template;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::auth::backend::AuthSession;
use crate::core::extractors::TemplateMeta;
use crate::core::state::AppState;
use crate::fluent_args;

use super::access::AdminAccessPerm;
use super::extractors::AdminModuleExtractor;
use super::module::AdminModule;

/// Template for the index page
#[derive(Template, TemplateResponse)]
#[template(path = "admin/index.html")]
struct AdminIndexTemplate {
    meta: TemplateMeta,
    grouped_admins: HashMap<&'static str, Vec<Arc<dyn AdminModule>>>,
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
    let mut grouped_admins: HashMap<&str, Vec<Arc<dyn AdminModule>>> = HashMap::new();

    for admin in &admins {
        if AdminAccessPerm::Any
            .is_valid_for(
                auth_session.user.as_ref(),
                &state.db_pool,
                admin.get_model_name(),
            )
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

/// Template is for a specific admin module index (usually listing items)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_index.html")]
struct AdminModelIndexTemplate {
    meta: TemplateMeta,
    admin_url: String,
    admin_model: Arc<dyn AdminModule>,
    rows: Vec<Value>,
}

/// Display the list of items for a specific admin module
pub async fn admin_list(
    AdminModuleExtractor(admin_model): AdminModuleExtractor,
    state: AppState,
    meta: TemplateMeta,
    auth_session: AuthSession,
    request: Request,
) -> Response {
    // TODO: Implement perm checks as extractors
    if !AdminAccessPerm::Any
        .is_valid_for(
            auth_session.user.as_ref(),
            &state.db_pool,
            admin_model.get_model_name(),
        )
        .await
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let rows = match admin_model.get_list(&state, &request).await {
        Ok(rows) => rows,
        Err(e) => return e.into_response(),
    };

    AdminModelIndexTemplate {
        meta,
        admin_url: state.settings.application.admin_url,
        admin_model,
        rows,
    }
    .into_response()
}

pub async fn admin_item(
    AdminModuleExtractor(admin_model): AdminModuleExtractor,
    state: AppState,
    meta: TemplateMeta,
    auth_session: AuthSession,
    request: Request,
) -> Response {
    "Hello".into_response()
}
