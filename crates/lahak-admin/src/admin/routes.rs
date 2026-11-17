//! Common routes used for the admin site.
use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Extension, OriginalUri, Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum_csrf::CsrfToken;
use tower_sessions::Session;

use crate::admin::list::{ListParams, ListView};
use crate::admin::module::{AdminCrudModule, AdminForm};
use crate::admin::templates::{
    AdminDeleteConfirmationTemplate, AdminIndexTemplate, AdminModelFormTemplate,
    AdminModelIndexTemplate,
};
use lahak_core::admin::{AdminAuthorizer, AdminMeta, AdminPermission};
use lahak_core::extractors::CsrfProtectedForm;
use lahak_core::extractors::TemplateMeta;
use lahak_core::forms::{CsrfForm, LahakForm};
use lahak_core::i18n_args;
use lahak_core::messages::{add_message, MessageLevel};
use lahak_core::state::AppState;

use super::extractors::{AdminAddAccess, AdminChangeAccess, AdminDeleteAccess, AdminListAccess};

pub async fn admin_index(
    State(state): State<AppState>,
    meta: TemplateMeta,
    Extension(modules): Extension<Arc<Vec<&'static AdminMeta>>>,
    Extension(authorizer): Extension<Arc<dyn AdminAuthorizer>>,
    request: Request,
) -> Response {
    let (mut parts, _) = request.into_parts();
    let mut grouped_admins: HashMap<&str, Vec<&'static AdminMeta>> = HashMap::new();
    for admin_meta in modules.iter().copied() {
        if authorizer
            .is_allowed(
                &mut parts,
                &state,
                admin_meta.model_name,
                AdminPermission::Any,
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

pub async fn admin_list<M: AdminCrudModule>(
    AdminListAccess::<M> { can_add, .. }: AdminListAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    RawQuery(raw_query): RawQuery,
    OriginalUri(original_uri): OriginalUri,
    request: Request,
) -> Response {
    let list_config = M::LIST;
    let params = ListParams::parse(raw_query.as_deref());
    let query = params.resolve(&list_config);
    let page = match M::get_list(&state, &query, &request).await {
        Ok(page) => page,
        Err(e) => return e.into_response(),
    };

    let total_pages = page.total.div_ceil(query.per_page).max(1);
    if query.page > total_pages {
        let location = list_page_location(original_uri.path(), total_pages);
        return Redirect::to(&location).into_response();
    }

    let admin_url = state.settings.application.admin_url;
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{}", M::META.model_name),
            meta.fluent(M::META.verbose_name_plural),
        ),
    ];
    let list = ListView::new(&meta, M::META, &list_config, &params, &query, page.total);
    AdminModelIndexTemplate {
        meta,
        admin_meta: M::META,
        rows: page.rows,
        breadcrumbs,
        can_add,
        list,
    }
    .into_response()
}

fn list_page_location(path: &str, page: usize) -> String {
    if page <= 1 {
        path.to_owned()
    } else {
        format!("{path}?page={page}")
    }
}

pub async fn admin_item_new<M: AdminCrudModule>(
    _access: AdminAddAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    token: CsrfToken,
) -> Response {
    let form = match M::get_add_form(&state).await {
        Ok(form) => form,
        Err(e) => return e.into_response(),
    };
    let template = render_form::<M, M::AddForm>(
        &state,
        meta,
        form,
        false,
        None,
        false,
        token.authenticity_token().unwrap(),
    );
    (token, template).into_response()
}

pub async fn admin_item_edit<M: AdminCrudModule>(
    _access: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(item_id): Path<String>,
    token: CsrfToken,
    Extension(authorizer): Extension<Arc<dyn AdminAuthorizer>>,
    request: Request,
) -> Response {
    let form = match M::get_edit_form(&state, &item_id).await {
        Ok(form) => form,
        Err(e) => return e.into_response(),
    };
    let (mut parts, _) = request.into_parts();
    let can_delete = M::supports_delete()
        && authorizer
            .is_allowed(
                &mut parts,
                &state,
                M::META.model_name,
                AdminPermission::Delete,
            )
            .await;
    let template = render_form::<M, M::EditForm>(
        &state,
        meta,
        form,
        true,
        Some(item_id),
        can_delete,
        token.authenticity_token().unwrap(),
    );
    (token, template).into_response()
}

fn render_form<M: AdminCrudModule, F: AdminForm>(
    state: &AppState,
    meta: TemplateMeta,
    form: Option<F>,
    is_edit: bool,
    item_id: Option<String>,
    can_delete: bool,
    authentication_token: String,
) -> AdminModelFormTemplate {
    let model_name = meta.fluent(M::META.verbose_name);
    let action_desc = if is_edit {
        meta.fluent_with_args("edit-model", i18n_args!("model_name" => model_name))
    } else {
        meta.fluent_with_args("add-model", i18n_args!("model_name" => model_name))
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
        can_delete,
        authentication_token,
    }
}

pub async fn admin_item_delete_confirm<M: AdminCrudModule>(
    _access: AdminDeleteAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(item_id): Path<String>,
    token: CsrfToken,
) -> Response {
    let item = match M::get_delete_item(&state, &item_id).await {
        Ok(item) => item,
        Err(e) => return e.into_response(),
    };
    let admin_url = state.settings.application.admin_url;
    let item_url = format!("{admin_url}/{}/{}", M::META.model_name, item_id);
    let delete_url = format!("{item_url}/delete");
    let breadcrumbs = vec![
        (admin_url.clone(), meta.fluent("admin")),
        (
            format!("{admin_url}/{}/", M::META.model_name),
            meta.fluent(M::META.verbose_name_plural),
        ),
        (item_url, item.clone()),
        (delete_url, meta.fluent("delete")),
    ];
    let template = AdminDeleteConfirmationTemplate {
        model_name: meta.fluent(M::META.verbose_name),
        meta,
        item_name: item,
        breadcrumbs,
        authentication_token: token.authenticity_token().unwrap(),
    };
    (token, template).into_response()
}

async fn submit_admin_form<M: AdminCrudModule, F: AdminForm>(
    state: &AppState,
    meta: TemplateMeta,
    session: &Session,
    item_id: Option<&str>,
    is_edit: bool,
    mut form: F,
) -> Response {
    let verbose_name = meta.fluent(M::META.verbose_name);

    // Populate dynamic choices and other application data before validation,
    // mirroring Django's Form.__init__ + ChoiceField.clean ordering.
    if let Err(e) = form.prepare(state).await {
        return e.into_response();
    }

    if !form.is_valid() {
        let authentication_token = form.authentication_token().to_owned();
        return render_form::<M, F>(
            state,
            meta,
            Some(form),
            is_edit,
            item_id.map(str::to_owned),
            false,
            authentication_token,
        )
        .into_response();
    }
    match form.submit(state, item_id).await {
        Ok(desc) => {
            let args = i18n_args!("model_name" => verbose_name, "item" => desc);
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

pub async fn admin_item_delete<M: AdminCrudModule>(
    _access: AdminDeleteAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    Path(item_id): Path<String>,
    CsrfProtectedForm(_form): CsrfProtectedForm<CsrfForm>,
) -> Response {
    if !M::supports_delete() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match M::delete(&state, &item_id).await {
        Ok(item) => {
            add_message(
                &session,
                meta.fluent_with_args(
                    "model-deleted",
                    i18n_args!("model_name" => meta.fluent(M::META.verbose_name), "item" => item),
                ),
                MessageLevel::Success,
            )
            .await;
            axum::response::Redirect::to(&format!(
                "{}/{}/",
                state.settings.application.admin_url,
                M::META.model_name
            ))
            .into_response()
        }
        Err(e) => e.into_response(),
    }
}

pub async fn admin_item_add_post<M: AdminCrudModule>(
    _access: AdminAddAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    CsrfProtectedForm(form): CsrfProtectedForm<M::AddForm>,
) -> Response {
    submit_admin_form::<M, M::AddForm>(&state, meta, &session, None, false, form).await
}

pub async fn admin_item_edit_post<M: AdminCrudModule>(
    _access: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    Path(item_id): Path<String>,
    CsrfProtectedForm(form): CsrfProtectedForm<M::EditForm>,
) -> Response {
    submit_admin_form::<M, M::EditForm>(&state, meta, &session, Some(&item_id), true, form).await
}
