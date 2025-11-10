//! Common routes used for the admin site
use std::collections::HashMap;
use std::sync::Arc;

use askama::Template;
use axum::extract::{Form, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::auth::backend::AuthSession;
use crate::core::state::AppState;
use crate::core::{extractors::TemplateMeta, forms::LahakForm};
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
    admin_model: Arc<dyn AdminModule>,
    rows: Vec<Value>,
    breadcrumbs: Vec<(String, String)>,
}

/// Display the list of items for a specific admin module
pub async fn admin_list(
    AdminModuleExtractor(admin_module): AdminModuleExtractor,
    State(state): State<AppState>,
    meta: TemplateMeta,
    auth_session: AuthSession,
    request: Request,
) -> Response {
    // TODO: Implement perm checks as extractors
    if !AdminAccessPerm::Any
        .is_valid_for(
            auth_session.user.as_ref(),
            &state.db_pool,
            admin_module.get_model_name(),
        )
        .await
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let rows = match admin_module.get_list(&state, &request).await {
        Ok(rows) => rows,
        Err(e) => return e.into_response(),
    };

    let admin_url = state.settings.application.admin_url;
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{}/{}", admin_url, admin_module.get_model_name()),
            meta.fluent(admin_module.get_verbose_name_plural()),
        ),
    ];

    AdminModelIndexTemplate {
        meta,
        admin_model: admin_module,
        rows,
        breadcrumbs,
    }
    .into_response()
}

/// Template for admin item form (create/edit)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_form.html")]
struct AdminModelFormTemplate {
    meta: TemplateMeta,
    admin_url: String,
    admin_model: Arc<dyn AdminModule>,
    form: Option<Box<dyn LahakForm>>,
    is_edit: bool,
    item_id: Option<String>,
    action_desc: String,
    breadcrumbs: Vec<(String, String)>,
}

/// Display/edit a specific item or create new item
pub async fn admin_item(
    AdminModuleExtractor(admin_module): AdminModuleExtractor,
    State(state): State<AppState>,
    meta: TemplateMeta,
    auth_session: AuthSession,
    request: Request,
) -> Response {
    if !AdminAccessPerm::Any
        .is_valid_for(
            auth_session.user.as_ref(),
            &state.db_pool,
            admin_module.get_model_name(),
        )
        .await
    {
        return StatusCode::FORBIDDEN.into_response();
    }

    let path = request.uri().path();
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    // Determine if this is create or edit
    let (is_edit, item_id) = if let Some(last_segment) = segments.last() {
        if *last_segment == "new" {
            (false, None)
        } else if *last_segment == admin_module.get_model_name() {
            (false, None) // List view, but this shouldn't happen here
        } else {
            (true, Some(last_segment.to_string()))
        }
    } else {
        (false, None)
    };

    // Get the form
    let form = if is_edit {
        if let Some(ref id) = item_id {
            match admin_module.populate_form(&state, id).await {
                Ok(form) => form,
                Err(e) => return e.into_response(),
            }
        } else {
            admin_module.create_form()
        }
    } else {
        admin_module.create_form()
    };

    let model_name = meta.fluent(admin_module.get_verbose_name());
    let action_desc = if is_edit {
        meta.fluent_with_args("edit-model", fluent_args!("model" => model_name))
    } else {
        meta.fluent_with_args("add-model", fluent_args!("model" => model_name))
    };

    let admin_url = &state.settings.application.admin_url;
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{}/{}", admin_url, admin_module.get_model_name()),
            meta.fluent(admin_module.get_verbose_name_plural()),
        ),
    ];

    AdminModelFormTemplate {
        meta,
        admin_url: state.settings.application.admin_url,
        admin_model: admin_module,
        form,
        is_edit,
        item_id,
        action_desc,
        breadcrumbs,
    }
    .into_response()
}

/// Handle form submission for admin items
pub async fn admin_item_post(
    AdminModuleExtractor(admin_module): AdminModuleExtractor,
    State(state): State<AppState>,
    meta: TemplateMeta,
    auth_session: AuthSession,
    Form(form_data): Form<HashMap<String, String>>,
) -> Response {
    if !AdminAccessPerm::Any
        .is_valid_for(
            auth_session.user.as_ref(),
            &state.db_pool,
            admin_module.get_model_name(),
        )
        .await
    {
        return StatusCode::FORBIDDEN.into_response();
    }

    // For now, assume new item creation since we can't easily determine from form data
    // In a real implementation, you might include an hidden field with the ID
    let (is_edit, item_id) = if form_data.contains_key("id") && !form_data["id"].is_empty() {
        (true, Some(form_data["id"].clone()))
    } else {
        (false, None)
    };

    // Process the form data
    let mut form = match admin_module.process_form_data(form_data).await {
        Ok(Some(form)) => form,
        Ok(None) => {
            return (StatusCode::BAD_REQUEST, "No form handler for this module").into_response();
        }
        Err(e) => return e.into_response(),
    };

    // Validate the form
    if !form.is_valid() {
        let action_desc = if is_edit {
            meta.fluent_with_args(
                "edit-model",
                fluent_args!("model_name" => admin_module.get_model_name() ),
            )
        } else {
            meta.fluent_with_args(
                "add-model",
                fluent_args!("model_name" => admin_module.get_model_name() ),
            )
        };
        let admin_url = &state.settings.application.admin_url;
        let breadcrumbs = vec![
            (admin_url.clone(), meta.fluent("admin")),
            (
                format!("{}/{}", admin_url, admin_module.get_model_name()),
                meta.fluent(admin_module.get_verbose_name_plural()),
            ),
        ];
        // Form has errors, redisplay with errors
        return AdminModelFormTemplate {
            meta,
            admin_url: state.settings.application.admin_url,
            admin_model: admin_module,
            form: Some(form),
            is_edit,
            item_id,
            action_desc,
            breadcrumbs,
        }
        .into_response();
    }

    // Form is valid, handle submission
    match admin_module
        .handle_form_submission(&state, item_id.as_deref(), form)
        .await
    {
        Ok(()) => {
            // Success - redirect to list view
            let redirect_url = format!(
                "{}/{}/",
                state.settings.application.admin_url,
                admin_module.get_model_name()
            );
            axum::response::Redirect::to(&redirect_url).into_response()
        }
        Err(e) => e.into_response(),
    }
}
