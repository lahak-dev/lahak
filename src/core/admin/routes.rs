//! Common routes used for the admin site
use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tower_sessions::Session;

use crate::auth::backend::AuthSession;
use crate::core::admin::module::{
    AdminForm, AdminFormContext, AdminListContext, AdminModule, FormSource,
};
use crate::core::admin::templates::{AdminIndexTemplate, DynTemplatePage};
use crate::core::messages::{add_message, MessageLevel};
use crate::core::state::AppState;
use crate::core::{extractors::TemplateMeta, forms::LahakForm};
use crate::fluent_args;

use super::access::AdminAccessPerm;
use super::errors::AdminError;
use super::extractors::{AdminAddAccess, AdminChangeAccess, AdminListAccess};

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
                admin.meta().model_name,
            )
            .await
        {
            grouped_admins
                .entry(admin.meta().group_title)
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

/// Display the list of items for a specific admin module
pub async fn admin_list(
    AdminListAccess {
        module: admin_module,
        can_add,
    }: AdminListAccess,
    State(state): State<AppState>,
    meta: TemplateMeta,
    request: Request,
) -> Response {
    let rows = match admin_module.get_list(&state, &request).await {
        Ok(rows) => rows,
        Err(e) => return e.into_response(),
    };

    let meta_info = admin_module.meta();
    let admin_url = state.settings.application.admin_url;
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{}/{}", admin_url, meta_info.model_name),
            meta.fluent(meta_info.verbose_name_plural),
        ),
    ];

    let ctx = AdminListContext {
        meta,
        admin_module: admin_module.clone(),
        rows,
        breadcrumbs,
        can_add,
    };

    match admin_module.get_index_template(ctx).await {
        Ok(page) => DynTemplatePage(page).into_response(),
        Err(e) => e.into_response(),
    }
}

/// Route to create a new item
pub async fn admin_item_new(
    AdminAddAccess(admin_module): AdminAddAccess,
    State(state): State<AppState>,
    meta: TemplateMeta,
) -> Response {
    let form = match admin_module.get_add_form(&state, FormSource::Empty).await {
        Ok(form_opt) => form_opt,
        Err(e) => return e.into_response(),
    };

    let meta_info = admin_module.meta();
    let model_name = meta.fluent(meta_info.verbose_name);
    let action_desc = meta.fluent_with_args("add-model", fluent_args!("model_name" => model_name));

    let admin_url = &state.settings.application.admin_url;

    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{}/", meta_info.model_name),
            meta.fluent(meta_info.verbose_name_plural),
        ),
        (
            format!("{admin_url}/{}/new", meta_info.model_name),
            action_desc.clone(),
        ),
    ];

    let ctx = AdminFormContext {
        meta,
        form: form.map(|f| f as Box<dyn LahakForm>),
        is_edit: false,
        item_id: None,
        action_desc,
        breadcrumbs,
    };

    match admin_module.get_add_form_template(ctx).await {
        Ok(page) => DynTemplatePage(page).into_response(),
        Err(e) => e.into_response(),
    }
}

/// Route to edit an existing item
pub async fn admin_item_edit(
    AdminChangeAccess(admin_module): AdminChangeAccess,
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(item_id): Path<String>,
) -> Response {
    let form = match admin_module
        .get_form(&state, FormSource::FromInstance(item_id.clone()))
        .await
    {
        Ok(form) => form,
        Err(e) => return e.into_response(),
    };

    let meta_info = admin_module.meta();
    let model_name = meta.fluent(meta_info.verbose_name);
    let action_desc = meta.fluent_with_args("edit-model", fluent_args!("model_name" => model_name));

    let admin_url = &state.settings.application.admin_url;
    let model_name = meta_info.model_name;

    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{}/", meta_info.model_name),
            meta.fluent(meta_info.verbose_name_plural),
        ),
        (
            format!("{admin_url}/{model_name}/{item_id}"),
            action_desc.clone(),
        ),
    ];

    let ctx = AdminFormContext {
        meta,
        form: form.map(|f| f as Box<dyn LahakForm>),
        is_edit: true,
        item_id: Some(item_id),
        action_desc,
        breadcrumbs,
    };

    match admin_module.get_edit_form_template(ctx).await {
        Ok(page) => DynTemplatePage(page).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn submit_admin_form(
    admin_module: Arc<dyn AdminModule>,
    state: &AppState,
    meta: TemplateMeta,
    session: &Session,
    item_id: Option<&str>,
    is_edit: bool,
    mut form: Box<dyn AdminForm>,
) -> Response {
    let meta_info = admin_module.meta();
    let verbose_name = meta.fluent(meta_info.verbose_name);
    if !form.is_valid() {
        let action_desc = if is_edit {
            meta.fluent_with_args("edit-model", fluent_args!("model_name" => verbose_name))
        } else {
            meta.fluent_with_args("add-model", fluent_args!("model_name" => verbose_name))
        };
        let admin_url = &state.settings.application.admin_url;
        let breadcrumbs = vec![
            (admin_url.clone(), meta.fluent("admin")),
            (
                format!("{}/{}", admin_url, meta_info.model_name),
                meta.fluent(meta_info.verbose_name_plural),
            ),
        ];
        let ctx = AdminFormContext {
            meta,
            form: Some(form as Box<dyn LahakForm>),
            is_edit,
            item_id: item_id.map(|id| id.to_string()),
            action_desc,
            breadcrumbs,
        };
        let template_result = if is_edit {
            admin_module.get_edit_form_template(ctx).await
        } else {
            admin_module.get_add_form_template(ctx).await
        };
        return match template_result {
            Ok(page) => DynTemplatePage(page).into_response(),
            Err(e) => e.into_response(),
        };
    }

    match form.submit(state, item_id).await {
        Ok(desc) => {
            let args = fluent_args!("model_name" => verbose_name, "item" => desc);
            let message = if is_edit {
                meta.fluent_with_args("model-updated", args)
            } else {
                meta.fluent_with_args("model-created", args)
            };
            add_message(session, message, MessageLevel::Success).await;
            let redirect_url = format!(
                "{}/{}/",
                state.settings.application.admin_url, meta_info.model_name
            );
            axum::response::Redirect::to(&redirect_url).into_response()
        }
        Err(e) => e.into_response(),
    }
}

fn form_from_request(
    result: Result<Option<Box<dyn AdminForm>>, AdminError>,
) -> Result<Box<dyn AdminForm>, Response> {
    match result {
        Ok(Some(form)) => Ok(form),
        Ok(None) => {
            Err((StatusCode::BAD_REQUEST, "No form handler for this module").into_response())
        }
        Err(e) => Err(e.into_response()),
    }
}

/// Handle form submission for a new admin item
pub async fn admin_item_add_post(
    AdminAddAccess(admin_module): AdminAddAccess,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    form_bytes: Bytes,
) -> Response {
    let form = match form_from_request(
        admin_module
            .get_add_form(&state, FormSource::FromRequest(form_bytes))
            .await,
    ) {
        Ok(form) => form,
        Err(response) => return response,
    };
    submit_admin_form(admin_module, &state, meta, &session, None, false, form).await
}

/// Handle form submission for an existing admin item
pub async fn admin_item_edit_post(
    AdminChangeAccess(admin_module): AdminChangeAccess,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    Path(item_id): Path<String>,
    form_bytes: Bytes,
) -> Response {
    let form = match form_from_request(
        admin_module
            .get_form(&state, FormSource::FromRequest(form_bytes))
            .await,
    ) {
        Ok(form) => form,
        Err(response) => return response,
    };
    submit_admin_form(
        admin_module,
        &state,
        meta,
        &session,
        Some(&item_id),
        true,
        form,
    )
    .await
}
