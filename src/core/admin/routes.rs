//! Common routes used for the admin site
use std::collections::HashMap;
use std::sync::Arc;

use askama::Template;
use axum::body::Bytes;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::auth::backend::AuthSession;
use crate::core::admin::module::FormSource;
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
        let admin_models = state.registry.admin_modules.read();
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
    can_add: bool,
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

    let can_add = AdminAccessPerm::Add
        .is_valid_for(
            auth_session.user.as_ref(),
            &state.db_pool,
            admin_module.get_model_name(),
        )
        .await;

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
        can_add,
    }
    .into_response()
}

/// Template for admin item form (create/edit)
#[derive(Template, TemplateResponse)]
#[template(path = "admin/model_form.html")]
struct AdminModelFormTemplate {
    meta: TemplateMeta,
    form: Option<Box<dyn LahakForm>>,
    is_edit: bool,
    item_id: Option<String>,
    action_desc: String,
    breadcrumbs: Vec<(String, String)>,
}

/// Route to create a new item
pub async fn admin_item_new(
    AdminModuleExtractor(admin_module): AdminModuleExtractor,
    State(state): State<AppState>,
    meta: TemplateMeta,
    auth_session: AuthSession,
) -> Response {
    if !AdminAccessPerm::Add
        .is_valid_for(
            auth_session.user.as_ref(),
            &state.db_pool,
            admin_module.get_model_name(),
        )
        .await
    {
        return StatusCode::FORBIDDEN.into_response();
    }

    // Get the form
    let form = match admin_module.get_add_form(FormSource::Empty).await {
        Ok(form_opt) => form_opt,
        Err(e) => return e.into_response(),
    };

    let model_name = meta.fluent(admin_module.get_verbose_name());
    let action_desc = meta.fluent_with_args("add-model", fluent_args!("model_name" => model_name));

    let admin_url = &state.settings.application.admin_url;
    let model_name = admin_module.get_model_name();

    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{model_name}/"),
            meta.fluent(admin_module.get_verbose_name_plural()),
        ),
        (format!("{admin_url}/{model_name}/new"), action_desc.clone()),
    ];

    AdminModelFormTemplate {
        meta,
        form,
        is_edit: false,
        item_id: None,
        action_desc,
        breadcrumbs,
    }
    .into_response()
}

/// Route to edit an existing item
pub async fn admin_item_edit(
    AdminModuleExtractor(admin_module): AdminModuleExtractor,
    State(state): State<AppState>,
    meta: TemplateMeta,
    auth_session: AuthSession,
    Path(item_id): Path<String>,
) -> Response {
    if !AdminAccessPerm::Change
        .is_valid_for(
            auth_session.user.as_ref(),
            &state.db_pool,
            admin_module.get_model_name(),
        )
        .await
    {
        return StatusCode::FORBIDDEN.into_response();
    }

    // Get the form
    let form = match admin_module
        .get_form(FormSource::FromInstance {
            id: &item_id,
            state: &state,
        })
        .await
    {
        Ok(form) => form,
        Err(e) => return e.into_response(),
    };

    let model_name = meta.fluent(admin_module.get_verbose_name());
    let action_desc = meta.fluent_with_args("edit-model", fluent_args!("model_name" => model_name));

    let admin_url = &state.settings.application.admin_url;
    let model_name = admin_module.get_model_name();
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{model_name}/"),
            meta.fluent(admin_module.get_verbose_name_plural()),
        ),
        (
            format!("{admin_url}/{model_name}/{item_id}",),
            action_desc.clone(),
        ),
    ];

    AdminModelFormTemplate {
        meta,
        form,
        is_edit: true,
        item_id: Some(item_id),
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
    form_bytes: Bytes,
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

    // Parse minimal form data to check for ID field
    let (is_edit, item_id) =
        match serde_urlencoded::from_bytes::<HashMap<String, String>>(&form_bytes) {
            Ok(data) => {
                if data.contains_key("id") && !data["id"].is_empty() {
                    (true, Some(data["id"].clone()))
                } else {
                    (false, None)
                }
            }
            Err(_) => (false, None),
        };

    // Process the form data
    let mut form = match admin_module
        .get_form(FormSource::FromRequest(&form_bytes))
        .await
    {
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
                fluent_args!("model_name" => meta.fluent(admin_module.get_verbose_name()) ),
            )
        } else {
            meta.fluent_with_args(
                "add-model",
                fluent_args!("model_name" => meta.fluent(admin_module.get_verbose_name()) ),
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
