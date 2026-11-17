//! Common routes used for the admin site.
use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Extension, OriginalUri, Path, RawQuery, Request, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum_csrf::CsrfToken;
use tower_sessions::Session;
use url::form_urlencoded;

use crate::admin::errors::AdminError;
use crate::admin::list::{
    list_page_url, AdminListConfig, AdminListFilterKind, DateSelection, FilterLabel,
    FilterOptionView, FilterView, ListFilterValue, ListOrder, ListParams, ListView, ListViewInput,
};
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
    let mut query = params.resolve(&list_config);
    let (parts, body) = request.into_parts();
    let resolved_filters =
        match resolve_filters::<M>(&state, &parts, &meta, &list_config, &params).await {
            Ok(filters) => filters,
            Err(error) => return error.into_response(),
        };
    query.filters = resolved_filters.values;
    let date_hierarchy = match list_config.date_hierarchy {
        Some(field) => {
            match M::get_date_hierarchy(&state, field, query.date.as_ref(), &parts).await {
                Ok(options) => Some(options),
                Err(error) => return error.into_response(),
            }
        }
        None => None,
    };
    let request = Request::from_parts(parts, body);
    let page = match M::get_list(&state, &query, &request).await {
        Ok(page) => page,
        Err(e) => return e.into_response(),
    };

    let total_pages = page.total.div_ceil(query.per_page).max(1);
    if query.page > total_pages {
        let location = list_page_location(
            original_uri.path(),
            total_pages,
            params.validated_sort(&list_config),
            &query.filters,
            query.date,
            query.search.as_deref(),
        );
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
    let list = ListView::new(ListViewInput {
        meta: &meta,
        admin_meta: M::META,
        config: &list_config,
        params: &params,
        query: &query,
        total: page.total,
        filters: resolved_filters.views,
        date_hierarchy,
        path: original_uri.path(),
    });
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

struct ResolvedFilters {
    views: Vec<FilterView>,
    values: Vec<ListFilterValue>,
}

async fn resolve_filters<M: AdminCrudModule>(
    state: &AppState,
    request: &Parts,
    meta: &TemplateMeta,
    config: &AdminListConfig,
    params: &ListParams,
) -> Result<ResolvedFilters, AdminError> {
    let mut views = Vec::new();
    let mut values = Vec::new();

    for filter in config.filters {
        let selected = params.raw_filter(filter.key);
        let title_id = filter
            .title
            .map(str::to_owned)
            .unwrap_or_else(|| filter.key.replace('_', "-"));
        let title = meta.fluent(&title_id);

        let mut options = Vec::new();
        let dropdown = match filter.kind {
            AdminListFilterKind::Boolean => {
                options.push(("true".to_owned(), meta.fluent("yes")));
                options.push(("false".to_owned(), meta.fluent("no")));
                false
            }
            AdminListFilterKind::Choices(choices) => {
                for choice in choices {
                    options.push((choice.value.to_owned(), meta.fluent(choice.label)));
                }
                false
            }
            AdminListFilterKind::Dynamic => {
                let dynamic = M::get_list_filter_options(state, filter, request).await?;
                if dynamic.is_empty() {
                    continue;
                }
                for option in dynamic {
                    if option.value.is_empty() {
                        continue;
                    }
                    let label = match option.label {
                        FilterLabel::Text(text) => text,
                        FilterLabel::MessageId(message_id) => meta.fluent(message_id),
                    };
                    let label = match option.count {
                        Some(count) => format!("{label} ({count})"),
                        None => label,
                    };
                    options.push((option.value, label));
                }
                true
            }
        };

        let selected_value = selected.and_then(|value| {
            options
                .iter()
                .any(|(option, _)| option == value)
                .then(|| value.to_owned())
        });
        if let Some(value) = &selected_value {
            values.push(ListFilterValue {
                key: filter.key.to_owned(),
                value: value.clone(),
            });
        }

        let mut view_options = Vec::with_capacity(options.len() + 1);
        view_options.push(FilterOptionView {
            value: String::new(),
            label: meta.fluent("all"),
            selected: selected_value.is_none(),
        });
        for (value, label) in options {
            view_options.push(FilterOptionView {
                selected: selected_value.as_deref() == Some(value.as_str()),
                value,
                label,
            });
        }

        views.push(FilterView {
            key: filter.key.to_owned(),
            title,
            dropdown,
            options: view_options,
        });
    }

    Ok(ResolvedFilters { views, values })
}

fn list_page_location(
    path: &str,
    page: usize,
    sort: Option<&ListOrder>,
    filters: &[ListFilterValue],
    date: Option<DateSelection>,
    search: Option<&str>,
) -> String {
    let query = list_page_url(page, sort, filters, date, search);
    if query == "?" {
        path.to_owned()
    } else {
        format!("{path}{query}")
    }
}

fn next_param(raw_query: Option<&str>) -> Option<String> {
    raw_query.and_then(|raw| {
        form_urlencoded::parse(raw.as_bytes())
            .find_map(|(key, value)| (key == "next").then(|| value.into_owned()))
    })
}

fn valid_next(state: &AppState, next: Option<&str>) -> Option<String> {
    let admin_prefix = format!(
        "{}/",
        state.settings.application.admin_url.trim_end_matches('/')
    );
    next.filter(|next| {
        next.starts_with('/')
            && !next.starts_with("//")
            && !next.contains('\\')
            && !next.contains('\r')
            && !next.contains('\n')
            && !next
                .split('/')
                .any(|segment| segment == "." || segment == "..")
            && next.starts_with(&admin_prefix)
    })
    .map(str::to_owned)
}

fn next_query_string(next: &str) -> String {
    let mut serializer = form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("next", next);
    format!("?{}", serializer.finish())
}

pub async fn admin_item_new<M: AdminCrudModule>(
    _access: AdminAddAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    RawQuery(raw_query): RawQuery,
    token: CsrfToken,
) -> Response {
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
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
        next,
    );
    (token, template).into_response()
}

#[allow(clippy::too_many_arguments)]
pub async fn admin_item_edit<M: AdminCrudModule>(
    _access: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    token: CsrfToken,
    Extension(authorizer): Extension<Arc<dyn AdminAuthorizer>>,
    request: Request,
) -> Response {
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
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
        next,
    );
    (token, template).into_response()
}

#[allow(clippy::too_many_arguments)]
fn render_form<M: AdminCrudModule, F: AdminForm>(
    state: &AppState,
    meta: TemplateMeta,
    form: Option<F>,
    is_edit: bool,
    item_id: Option<String>,
    can_delete: bool,
    authentication_token: String,
    next: Option<String>,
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
    let cancel_url = next.clone().unwrap_or_else(|| breadcrumbs[1].0.clone());
    let next_query = next.as_deref().map(next_query_string).unwrap_or_default();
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
        cancel_url,
        next_query,
    }
}

pub async fn admin_item_delete_confirm<M: AdminCrudModule>(
    _access: AdminDeleteAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    token: CsrfToken,
) -> Response {
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    let item = match M::get_delete_item(&state, &item_id).await {
        Ok(item) => item,
        Err(e) => return e.into_response(),
    };
    let admin_url = state.settings.application.admin_url;
    let base_item_url = format!("{admin_url}/{}/{}", M::META.model_name, item_id);
    let next_query = next.as_deref().map(next_query_string).unwrap_or_default();
    let item_url = format!("{base_item_url}{next_query}");
    let delete_url = format!("{base_item_url}/delete{next_query}");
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
    next: Option<&str>,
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
            next.map(str::to_owned),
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
            let redirect_url = next.map(str::to_owned).unwrap_or_else(|| {
                format!(
                    "{}/{}/",
                    state.settings.application.admin_url,
                    M::META.model_name
                )
            });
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
    RawQuery(raw_query): RawQuery,
    CsrfProtectedForm(_form): CsrfProtectedForm<CsrfForm>,
) -> Response {
    if !M::supports_delete() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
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
            let redirect_url = next.unwrap_or_else(|| {
                format!(
                    "{}/{}/",
                    state.settings.application.admin_url,
                    M::META.model_name
                )
            });
            axum::response::Redirect::to(&redirect_url).into_response()
        }
        Err(e) => e.into_response(),
    }
}

pub async fn admin_item_add_post<M: AdminCrudModule>(
    _access: AdminAddAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    RawQuery(raw_query): RawQuery,
    CsrfProtectedForm(form): CsrfProtectedForm<M::AddForm>,
) -> Response {
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    submit_admin_form::<M, M::AddForm>(&state, meta, &session, None, false, form, next.as_deref())
        .await
}

pub async fn admin_item_edit_post<M: AdminCrudModule>(
    _access: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    CsrfProtectedForm(form): CsrfProtectedForm<M::EditForm>,
) -> Response {
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    submit_admin_form::<M, M::EditForm>(
        &state,
        meta,
        &session,
        Some(&item_id),
        true,
        form,
        next.as_deref(),
    )
    .await
}
