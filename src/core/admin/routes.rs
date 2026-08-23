//! Common routes used for the admin site.
use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Extension, Form, Path, Request, State};
use axum::response::{IntoResponse, Response};
use tower_sessions::Session;

use crate::auth::backend::AuthSession;
use crate::core::admin::module::{AdminForm, AdminMeta, AdminModule};
use crate::core::admin::templates::{
    AdminIndexTemplate, AdminModelFormTemplate, AdminModelIndexTemplate,
};
use crate::core::extractors::TemplateMeta;
use crate::core::forms::LahakForm;
use crate::core::messages::{add_message, MessageLevel};
use crate::core::state::AppState;
use crate::fluent_args;

use super::access::AdminAccessPerm;
use super::extractors::{AdminAddAccess, AdminChangeAccess, AdminListAccess};

pub async fn admin_index(
    State(state): State<AppState>,
    meta: TemplateMeta,
    auth_session: AuthSession,
    Extension(modules): Extension<Arc<Vec<&'static AdminMeta>>>,
) -> Response {
    let mut grouped_admins: HashMap<&str, Vec<&'static AdminMeta>> = HashMap::new();
    for admin_meta in modules.iter().copied() {
        if AdminAccessPerm::Any
            .is_valid_for(
                auth_session.user.as_ref(),
                &state.db_pool,
                admin_meta.model_name,
            )
            .await
        {
            grouped_admins
                .entry(admin_meta.group_title)
                .or_default()
                .push(admin_meta);
        }
    }
    AdminIndexTemplate {
        meta,
        grouped_admins,
        admin_url: state.settings.application.admin_url,
    }
    .into_response()
}

pub async fn admin_list<M: AdminModule>(
    AdminListAccess::<M> { can_add, .. }: AdminListAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    request: Request,
) -> Response {
    let rows = match M::get_list(&state, &request).await {
        Ok(rows) => rows,
        Err(e) => return e.into_response(),
    };
    let admin_url = state.settings.application.admin_url;
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{}", M::META.model_name),
            meta.fluent(M::META.verbose_name_plural),
        ),
    ];
    AdminModelIndexTemplate {
        meta,
        admin_meta: M::META,
        rows,
        breadcrumbs,
        can_add,
    }
    .into_response()
}

pub async fn admin_item_new<M: AdminModule>(
    _access: AdminAddAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
) -> Response {
    let form = match M::get_add_form(&state).await {
        Ok(form) => form,
        Err(e) => return e.into_response(),
    };
    render_form::<M, M::AddForm>(&state, meta, form, false, None).into_response()
}

pub async fn admin_item_edit<M: AdminModule>(
    _access: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(item_id): Path<String>,
) -> Response {
    let form = match M::get_edit_form(&state, &item_id).await {
        Ok(form) => form,
        Err(e) => return e.into_response(),
    };
    render_form::<M, M::EditForm>(&state, meta, form, true, Some(item_id)).into_response()
}

fn render_form<M: AdminModule, F: AdminForm>(
    state: &AppState,
    meta: TemplateMeta,
    form: Option<F>,
    is_edit: bool,
    item_id: Option<String>,
) -> AdminModelFormTemplate {
    let model_name = meta.fluent(M::META.verbose_name);
    let action_desc = if is_edit {
        meta.fluent_with_args("edit-model", fluent_args!("model_name" => model_name))
    } else {
        meta.fluent_with_args("add-model", fluent_args!("model_name" => model_name))
    };
    let admin_url = &state.settings.application.admin_url;
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{}/", M::META.model_name),
            meta.fluent(M::META.verbose_name_plural),
        ),
        (
            format!(
                "{admin_url}/{}/{}",
                M::META.model_name,
                item_id.as_deref().unwrap_or("new")
            ),
            action_desc.clone(),
        ),
    ];
    AdminModelFormTemplate {
        meta,
        form: form.map(|form| Box::new(form) as Box<dyn LahakForm>),
        is_edit,
        item_id: item_id.clone(),
        action_desc,
        breadcrumbs,
        actions: M::get_form_actions(item_id.as_deref()),
    }
}

async fn submit_admin_form<M: AdminModule, F: AdminForm>(
    state: &AppState,
    meta: TemplateMeta,
    session: &Session,
    item_id: Option<&str>,
    is_edit: bool,
    mut form: F,
) -> Response {
    let verbose_name = meta.fluent(M::META.verbose_name);
    if !form.is_valid() {
        return render_form::<M, F>(state, meta, Some(form), is_edit, item_id.map(str::to_owned))
            .into_response();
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
                state.settings.application.admin_url,
                M::META.model_name
            );
            axum::response::Redirect::to(&redirect_url).into_response()
        }
        Err(e) => e.into_response(),
    }
}

pub async fn admin_item_add_post<M: AdminModule>(
    _access: AdminAddAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    Form(form): Form<M::AddForm>,
) -> Response {
    submit_admin_form::<M, M::AddForm>(&state, meta, &session, None, false, form).await
}

pub async fn admin_item_edit_post<M: AdminModule>(
    _access: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    Path(item_id): Path<String>,
    Form(form): Form<M::EditForm>,
) -> Response {
    submit_admin_form::<M, M::EditForm>(&state, meta, &session, Some(&item_id), true, form).await
}
