//! Common routes used for the admin site.
use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Extension, OriginalUri, Path, RawQuery, Request, State};
use axum::http::header::VARY;
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum_csrf::CsrfToken;
use axum_htmx::{HxBoosted, HxRedirect, HxRequest, HxTarget};
use tower_sessions::Session;
use url::form_urlencoded;

use crate::admin::errors::AdminError;
use crate::admin::history::{
    build_history_pagination, format_action_time, AdminAction, AdminHistory, AdminLogEntry,
    NewAdminLogEntry, HISTORY_PAGE_SIZE, RECENT_ACTION_LIMIT,
};
use crate::admin::list::{
    list_page_url, AdminListConfig, AdminListFilterKind, DateSelection, FilterLabel,
    FilterOptionView, FilterView, ListFilterValue, ListOrder, ListParams, ListView, ListViewInput,
};
use crate::admin::module::{AdminCrudModule, AdminForm};
use crate::admin::route_names;
use crate::admin::templates::{
    AdminDeleteConfirmationTemplate, AdminFormSection, AdminHistoryEntryView,
    AdminHistoryPartialTemplate, AdminHistoryTemplate, AdminIndexTemplate,
    AdminModelFormPartialTemplate, AdminModelFormTemplate, AdminModelIndexTemplate, AdminModelLink,
    AdminModelListTemplate, RecentActionView,
};
use lahak_core::admin::{
    audit_admin_denied, audit_admin_failure, audit_admin_success, AdminActor, AdminAuthorizer,
    AdminMeta, AdminPermission,
};
use lahak_core::extractors::CsrfProtectedForm;
use lahak_core::extractors::TemplateMeta;
use lahak_core::forms::{CsrfForm, LahakForm};
use lahak_core::i18n_args;
use lahak_core::messages::{add_message, MessageLevel};
use lahak_core::state::AppState;
use lahak_core::urls::{Url, UrlArgs};

use super::extractors::{
    AdminAddAccess, AdminChangeAccess, AdminDeleteAccess, AdminFormSubmission, AdminHistoryAccess,
    AdminListAccess, SaveAction,
};
use super::reverse_url;

const ADMIN_LIST_PAGE_ID: &str = "admin-list-page";
const ADMIN_HISTORY_PAGE_ID: &str = "admin-history-page";
const ADMIN_MODEL_FORM_ID: &str = "admin-model-form";
const HTMX_VARY_HEADERS: &str = "HX-Request, HX-Boosted, HX-Target";

#[derive(Clone, Debug)]
struct HtmxRequestInfo {
    request: bool,
    boosted: bool,
    target: Option<String>,
}

impl HtmxRequestInfo {
    fn from_extractors(
        HxRequest(request): HxRequest,
        HxBoosted(boosted): HxBoosted,
        HxTarget(target): HxTarget,
    ) -> Self {
        Self {
            request,
            boosted,
            target,
        }
    }

    /// Return whether this is a targeted fragment request for `target_id`.
    ///
    /// Full-page navigation, including boosted navigation and requests without
    /// a matching target, always falls back to the complete document.
    fn is_fragment(&self, target_id: &str) -> bool {
        self.request && !self.boosted && self.target.as_deref() == Some(target_id)
    }

    fn is_request(&self) -> bool {
        self.request
    }
}

fn with_htmx_vary(mut response: Response) -> Response {
    response
        .headers_mut()
        .append(VARY, HeaderValue::from_static(HTMX_VARY_HEADERS));
    response
}

/// Render the admin dashboard.
pub async fn admin_index(
    State(state): State<AppState>,
    meta: TemplateMeta,
    actor: AdminActor,
    Extension(modules): Extension<Arc<Vec<&'static AdminMeta>>>,
    Extension(authorizer): Extension<Arc<dyn AdminAuthorizer>>,
    history: Option<Extension<Arc<dyn AdminHistory>>>,
    request: Request,
) -> Response {
    let (mut parts, _) = request.into_parts();
    let mut grouped_admins: HashMap<&str, Vec<AdminModelLink>> = HashMap::new();
    let mut authorized_modules: HashMap<&str, &'static AdminMeta> = HashMap::new();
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
                .push(AdminModelLink {
                    meta: admin_meta,
                    url: reverse_url(
                        &state,
                        &route_names::changelist(admin_meta.model_name),
                        UrlArgs::new(),
                    ),
                });
            authorized_modules.insert(admin_meta.model_name, admin_meta);
        }
    }

    let history_enabled = history.is_some();
    let recent_actions = match (actor.user_id, history) {
        (Some(user_id), Some(Extension(history))) => history
            .recent_for_user(&state, user_id, RECENT_ACTION_LIMIT)
            .await
            .map(|entries| build_recent_actions(&state, &meta, &authorized_modules, entries))
            .unwrap_or_else(|error| {
                tracing::error!(error = %error, "failed to load recent admin actions");
                Vec::new()
            }),
        _ => Vec::new(),
    };

    AdminIndexTemplate {
        meta,
        grouped_admins,
        recent_actions,
        history_enabled,
    }
    .into_response()
}

fn build_recent_actions(
    state: &AppState,
    meta: &TemplateMeta,
    modules: &HashMap<&str, &'static AdminMeta>,
    entries: Vec<AdminLogEntry>,
) -> Vec<RecentActionView> {
    entries
        .into_iter()
        .filter_map(|entry| {
            let admin_meta = modules.get(entry.model_name.as_str())?;
            let url = if entry.action.is_deletion() {
                None
            } else {
                entry.object_id.as_deref().map(|object_id| {
                    reverse_url(
                        state,
                        &route_names::change(admin_meta.model_name),
                        UrlArgs::new().insert("item_id", object_id),
                    )
                })
            };
            Some(RecentActionView {
                object_repr: entry.object_repr,
                model_label: meta.fluent(admin_meta.verbose_name),
                url,
                is_addition: entry.action.is_addition(),
                is_change: entry.action.is_change(),
                is_deletion: entry.action.is_deletion(),
                action_label: meta.fluent(entry.action.message_id()),
            })
        })
        .collect()
}

/// Render a paginated CRUD list page.
#[allow(clippy::too_many_arguments)]
pub async fn admin_list<M: AdminCrudModule>(
    AdminListAccess::<M> { can_add, .. }: AdminListAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    RawQuery(raw_query): RawQuery,
    OriginalUri(original_uri): OriginalUri,
    hx_request: HxRequest,
    hx_boosted: HxBoosted,
    hx_target: HxTarget,
    request: Request,
) -> Response {
    let htmx = HtmxRequestInfo::from_extractors(hx_request, hx_boosted, hx_target);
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

    let breadcrumbs = vec![
        (
            reverse_url(&state, route_names::index(), UrlArgs::new()),
            meta.fluent("admin"),
        ),
        (
            reverse_url(
                &state,
                &route_names::changelist(M::META.model_name),
                UrlArgs::new(),
            ),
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
        full_total: page.full_total,
        filters: resolved_filters.views,
        date_hierarchy,
        path: original_uri.path(),
    });
    let add_url = reverse_url(
        &state,
        &route_names::add(M::META.model_name),
        UrlArgs::new(),
    );
    let change_route = route_names::change(M::META.model_name);
    let response = if htmx.is_fragment(ADMIN_LIST_PAGE_ID) {
        AdminModelListTemplate {
            meta,
            admin_meta: M::META,
            rows: page.rows,
            can_add,
            add_url,
            change_route,
            list,
        }
        .into_response()
    } else {
        AdminModelIndexTemplate {
            meta,
            admin_meta: M::META,
            rows: page.rows,
            breadcrumbs,
            can_add,
            add_url,
            change_route,
            list,
        }
        .into_response()
    };
    with_htmx_vary(response)
}

fn history_page(raw_query: Option<&str>) -> usize {
    raw_query
        .and_then(|raw| {
            form_urlencoded::parse(raw.as_bytes())
                .find_map(|(key, value)| (key == "page").then_some(value))
        })
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1)
}

#[allow(clippy::too_many_arguments)]
/// Render an item's admin history page.
pub async fn admin_item_history<M: AdminCrudModule>(
    _access: AdminHistoryAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    actor: AdminActor,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    OriginalUri(original_uri): OriginalUri,
    hx_request: HxRequest,
    hx_boosted: HxBoosted,
    hx_target: HxTarget,
    history: Option<Extension<Arc<dyn AdminHistory>>>,
) -> Response {
    let htmx = HtmxRequestInfo::from_extractors(hx_request, hx_boosted, hx_target);
    let Some(Extension(history)) = history else {
        return StatusCode::NOT_FOUND.into_response();
    };

    if let Err(error) = M::authorize_view(&state, actor, &item_id).await {
        audit_admin_denied(
            "admin.history_view",
            M::META.model_name,
            Some(&item_id),
            actor,
        );
        return error.into_response();
    }

    let object_repr = match M::get_delete_item(&state, &item_id).await {
        Ok(repr) => repr,
        Err(error) => return error.into_response(),
    };
    let page = history_page(raw_query.as_deref());
    let page = match history
        .object_history(
            &state,
            M::META.model_name,
            &item_id,
            page,
            HISTORY_PAGE_SIZE,
        )
        .await
    {
        Ok(page) => page,
        Err(error) => {
            tracing::error!(error = %error, "failed to load admin history");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let pagination = build_history_pagination(
        &meta,
        original_uri.path(),
        page.total,
        page.page,
        page.per_page,
    );
    let entries = page
        .entries
        .into_iter()
        .map(|entry| AdminHistoryEntryView {
            action_time: format_action_time(entry.action_time, &meta),
            username: entry
                .username
                .unwrap_or_else(|| meta.fluent("unknown-user")),
            action_label: meta.fluent(entry.action.message_id()),
        })
        .collect();
    let breadcrumbs = vec![
        (
            reverse_url(&state, route_names::index(), UrlArgs::new()),
            meta.fluent("admin"),
        ),
        (
            reverse_url(
                &state,
                &route_names::changelist(M::META.model_name),
                UrlArgs::new(),
            ),
            meta.fluent(M::META.verbose_name_plural),
        ),
        (
            reverse_url(
                &state,
                &route_names::change(M::META.model_name),
                UrlArgs::new().insert("item_id", &item_id),
            ),
            object_repr.clone(),
        ),
        (original_uri.path().to_owned(), meta.fluent("history")),
    ];

    let title = meta.fluent_with_args("history-for", i18n_args!("item" => object_repr.clone()));
    let response = if htmx.is_fragment(ADMIN_HISTORY_PAGE_ID) {
        AdminHistoryPartialTemplate {
            meta,
            title,
            entries,
            pagination,
        }
        .into_response()
    } else {
        AdminHistoryTemplate {
            meta,
            breadcrumbs,
            title,
            entries,
            pagination,
        }
        .into_response()
    };
    with_htmx_vary(response)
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

/// Upper bound for a preserved `next` value.
const MAX_NEXT_LENGTH: usize = 2_048;

fn valid_next(state: &AppState, next: Option<&str>) -> Option<String> {
    valid_next_value(&state.settings.application.admin_url, next?)
}

fn valid_next_value(admin_url: &str, next: &str) -> Option<String> {
    if next.len() > MAX_NEXT_LENGTH
        || !next.starts_with('/')
        || next.starts_with("//")
        || next.contains(['\\', '\r', '\n', '\0'])
    {
        return None;
    }

    let admin_prefix = format!("{}/", admin_url.trim_end_matches('/'));
    if !next.starts_with(&admin_prefix) {
        return None;
    }

    let path_end = next.find(['?', '#']).unwrap_or(next.len());
    let path = &next[..path_end];
    if path_has_unsafe_encoding(path) {
        return None;
    }
    if path
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return None;
    }

    Some(next.to_owned())
}

/// Reject percent-encoded path delimiters and dot segments at any encoding
/// depth. Browsers decode and normalize these when following a `Location`
/// header, so a value that looks harmless to a single decoder may still escape
/// the intended admin path.
fn path_has_unsafe_encoding(path: &str) -> bool {
    const UNSAFE: &[&str] = &["%2e", "%2f", "%5c", "%00", "%0d", "%0a", "%09"];

    let mut current = path.to_ascii_lowercase();
    for _ in 0..4 {
        if UNSAFE.iter().any(|encoded| current.contains(encoded)) {
            return true;
        }
        // Catch another layer of encoding such as %252e -> %2e.
        let next = current.replace("%25", "%");
        if next == current {
            break;
        }
        current = next;
    }
    false
}

fn next_query_string(next: &str) -> String {
    let mut serializer = form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("next", next);
    format!("?{}", serializer.finish())
}

/// Render the create form for an admin module.
pub async fn admin_item_new<M: AdminCrudModule>(
    AdminAddAccess { can_change, .. }: AdminAddAccess<M>,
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
        None,
        None,
        can_change,
        true,
    );
    (token, template).into_response()
}

#[allow(clippy::too_many_arguments)]
/// Render the edit form for an admin item.
pub async fn admin_item_edit<M: AdminCrudModule>(
    AdminChangeAccess { can_add, .. }: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    actor: AdminActor,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    token: CsrfToken,
    Extension(authorizer): Extension<Arc<dyn AdminAuthorizer>>,
    history: Option<Extension<Arc<dyn AdminHistory>>>,
    request: Request,
) -> Response {
    if let Err(error) = M::authorize_edit(&state, actor, &item_id).await {
        audit_admin_denied("admin.edit_view", M::META.model_name, Some(&item_id), actor);
        return error.into_response();
    }
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    let form = match M::get_edit_form(&state, &meta, &item_id).await {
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
    let history_url = history.map(|_| {
        reverse_url(
            &state,
            &route_names::history(M::META.model_name),
            UrlArgs::new().insert("item_id", &item_id),
        )
    });
    let view_on_site_url = match M::view_on_site_url(&state, &meta, &item_id, form.as_ref()).await {
        Ok(url) => url.map(Url::into_string),
        Err(error) => return error.into_response(),
    };
    let template = render_form::<M, M::EditForm>(
        &state,
        meta,
        form,
        true,
        Some(item_id),
        can_delete,
        token.authenticity_token().unwrap(),
        next,
        history_url,
        view_on_site_url,
        true,
        can_add,
    );
    (token, template).into_response()
}

/// Group rendered form fields into the module's configured sections.
///
/// Returns an empty vector when the module does not configure fieldsets, so the
/// template keeps its flat layout. Fields that are not named by any section are
/// appended to an untitled section.
fn build_sections<M: AdminCrudModule>(
    fields: Vec<lahak_core::forms::BoundField<'_>>,
    meta: &TemplateMeta,
    is_add: bool,
) -> Vec<AdminFormSection> {
    let fieldsets = M::fieldsets(is_add);
    if fieldsets.is_empty() {
        // Modules without a fieldset configuration still get the admin row
        // layout, wrapped in one untitled section.
        return vec![AdminFormSection {
            title: None,
            description: None,
            fields: fields.iter().map(|field| field.render(meta)).collect(),
        }];
    }

    let mut used = std::collections::HashSet::new();
    let mut sections = Vec::new();
    for fieldset in fieldsets {
        let mut rendered = Vec::new();
        for name in fieldset.fields {
            if let Some(field) = fields.iter().find(|field| field.name == *name) {
                used.insert(field.name.clone());
                rendered.push(field.render(meta));
            }
        }
        if !rendered.is_empty() || fieldset.title.is_some() {
            sections.push(AdminFormSection {
                title: fieldset.title.map(|title| meta.fluent(title)),
                description: fieldset.description.map(|text| meta.fluent(text)),
                fields: rendered,
            });
        }
    }

    let leftover: Vec<String> = fields
        .iter()
        .filter(|field| !used.contains(&field.name))
        .map(|field| field.render(meta))
        .collect();
    if !leftover.is_empty() {
        sections.push(AdminFormSection {
            title: None,
            description: None,
            fields: leftover,
        });
    }

    sections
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
    history_url: Option<String>,
    view_on_site_url: Option<String>,
    show_save_continue: bool,
    show_save_add_another: bool,
) -> AdminModelFormTemplate {
    let model_name = meta.fluent(M::META.verbose_name);
    let action_desc = if is_edit {
        meta.fluent_with_args("edit-model", i18n_args!("model_name" => model_name))
    } else {
        meta.fluent_with_args("add-model", i18n_args!("model_name" => model_name))
    };
    let list_url = next.clone().unwrap_or_else(|| {
        reverse_url(
            state,
            &route_names::changelist(M::META.model_name),
            UrlArgs::new(),
        )
    });
    let next_query = next.as_deref().map(next_query_string).unwrap_or_default();
    let item_url = if is_edit {
        item_id.as_deref().map(|id| {
            reverse_url(
                state,
                &route_names::change(M::META.model_name),
                UrlArgs::new().insert("item_id", id),
            )
        })
    } else {
        Some(reverse_url(
            state,
            &route_names::add(M::META.model_name),
            UrlArgs::new(),
        ))
    };
    let delete_url = if can_delete && is_edit {
        item_id.as_deref().map(|id| {
            reverse_url(
                state,
                &route_names::delete(M::META.model_name),
                UrlArgs::new().insert("item_id", id),
            )
        })
    } else {
        None
    };
    let form_action_url = item_url
        .as_deref()
        .map(|url| format!("{url}{next_query}"))
        .unwrap_or_default();
    let breadcrumbs = vec![
        (
            reverse_url(state, route_names::index(), UrlArgs::new()),
            meta.fluent("admin"),
        ),
        (list_url, meta.fluent(M::META.verbose_name_plural)),
        (
            item_url.unwrap_or_else(|| {
                reverse_url(state, &route_names::add(M::META.model_name), UrlArgs::new())
            }),
            action_desc.clone(),
        ),
    ];
    // Render section HTML before boxing the form, because the box owns the
    // form's bound fields and cannot be borrowed by the template afterward.
    let sections = form
        .as_ref()
        .map(|form| build_sections::<M>(form.fields(), &meta, !is_edit))
        .unwrap_or_default();
    AdminModelFormTemplate {
        meta,
        form: form.map(|form| Box::new(form) as Box<dyn LahakForm>),
        sections,
        is_edit,
        item_id: item_id.clone(),
        action_desc,
        breadcrumbs,
        actions: M::get_form_actions(item_id.as_deref()),
        can_delete,
        authentication_token,
        next_query,
        history_url,
        view_on_site_url,
        delete_url,
        form_action_url,
        show_save_continue,
        show_save_add_another,
    }
}

/// Render the delete confirmation page for an admin item.
pub async fn admin_item_delete_confirm<M: AdminCrudModule>(
    _access: AdminDeleteAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    actor: AdminActor,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    token: CsrfToken,
) -> Response {
    if let Err(error) = M::authorize_delete(&state, actor, &item_id).await {
        audit_admin_denied(
            "admin.delete_confirm_view",
            M::META.model_name,
            Some(&item_id),
            actor,
        );
        return error.into_response();
    }
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    let item = match M::get_delete_item(&state, &item_id).await {
        Ok(item) => item,
        Err(e) => return e.into_response(),
    };
    let next_query = next.as_deref().map(next_query_string).unwrap_or_default();
    let item_url = reverse_url(
        &state,
        &route_names::change(M::META.model_name),
        UrlArgs::new().insert("item_id", &item_id),
    );
    let item_url = format!("{item_url}{next_query}");
    let delete_url = reverse_url(
        &state,
        &route_names::delete(M::META.model_name),
        UrlArgs::new().insert("item_id", &item_id),
    );
    let delete_url = format!("{delete_url}{next_query}");
    let list_url = next.clone().unwrap_or_else(|| {
        reverse_url(
            &state,
            &route_names::changelist(M::META.model_name),
            UrlArgs::new(),
        )
    });
    let breadcrumbs = vec![
        (
            reverse_url(&state, route_names::index(), UrlArgs::new()),
            meta.fluent("admin"),
        ),
        (list_url, meta.fluent(M::META.verbose_name_plural)),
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

#[allow(clippy::too_many_arguments)]
async fn submit_admin_form<M: AdminCrudModule, F: AdminForm>(
    state: &AppState,
    meta: TemplateMeta,
    session: &Session,
    actor: AdminActor,
    item_id: Option<&str>,
    is_edit: bool,
    mut form: F,
    next: Option<&str>,
    history: Option<Arc<dyn AdminHistory>>,
    htmx: &HtmxRequestInfo,
    save_action: SaveAction,
    show_save_continue: bool,
    show_save_add_another: bool,
) -> Response {
    let verbose_name = meta.fluent(M::META.verbose_name);
    let action = if is_edit {
        "admin.update"
    } else {
        "admin.create"
    };

    // Privileged form fields are authorized before validation so a client
    // cannot use a malformed form to probe whether a field would be accepted.
    if let Err(e) = form.authorize(state, actor, item_id).await {
        audit_admin_denied(action, M::META.model_name, item_id, actor);
        return e.into_response();
    }

    // Populate dynamic choices and other application data before validation,
    // mirroring Django's Form.__init__ + ChoiceField.clean ordering.
    if let Err(e) = form.prepare(state, &meta, item_id).await {
        return e.into_response();
    }

    if !form.is_valid() {
        let authentication_token = form.authentication_token().to_owned();
        let history_url = if is_edit && history.is_some() {
            item_id.map(|id| {
                reverse_url(
                    state,
                    &route_names::history(M::META.model_name),
                    UrlArgs::new().insert("item_id", id),
                )
            })
        } else {
            None
        };
        let view_on_site_url = if is_edit {
            match item_id {
                Some(id) => match M::view_on_site_url(state, &meta, id, None).await {
                    Ok(url) => url.map(Url::into_string),
                    Err(error) => return error.into_response(),
                },
                None => None,
            }
        } else {
            None
        };
        let template = render_form::<M, F>(
            state,
            meta,
            Some(form),
            is_edit,
            item_id.map(str::to_owned),
            false,
            authentication_token,
            next.map(str::to_owned),
            history_url,
            view_on_site_url,
            show_save_continue,
            show_save_add_another,
        );
        let response = if htmx.is_fragment(ADMIN_MODEL_FORM_ID) {
            AdminModelFormPartialTemplate::from_full(template).into_response()
        } else {
            template.into_response()
        };
        return with_htmx_vary(response);
    }
    match form.submit(state, item_id).await {
        Ok(result) => {
            let object_id = result.object_id.as_deref().or(item_id);
            record_history(
                state,
                history.as_deref(),
                NewAdminLogEntry {
                    actor,
                    model_name: M::META.model_name,
                    object_id,
                    object_repr: &result.object_repr,
                    action: if is_edit {
                        AdminAction::Change
                    } else {
                        AdminAction::Addition
                    },
                },
            )
            .await;
            audit_admin_success(action, M::META.model_name, object_id, actor);
            let args = i18n_args!("model_name" => verbose_name, "item" => result.object_repr);
            let message = if is_edit {
                meta.fluent_with_args("model-updated", args)
            } else {
                meta.fluent_with_args("model-created", args)
            };
            add_message(session, message, MessageLevel::Success).await;
            let next_query = next.map(next_query_string).unwrap_or_default();
            let list_url = next.map(str::to_owned).unwrap_or_else(|| {
                reverse_url(
                    state,
                    &route_names::changelist(M::META.model_name),
                    UrlArgs::new(),
                )
            });
            let edit_url = object_id.map(|id| {
                let url = reverse_url(
                    state,
                    &route_names::change(M::META.model_name),
                    UrlArgs::new().insert("item_id", id),
                );
                format!("{url}{next_query}")
            });
            let add_url = format!(
                "{}{}",
                reverse_url(state, &route_names::add(M::META.model_name), UrlArgs::new(),),
                next_query
            );
            let redirect_url = match save_action {
                SaveAction::Save => list_url,
                SaveAction::Continue => edit_url.unwrap_or(list_url),
                SaveAction::AddAnother => add_url,
            };
            let response = if htmx.is_request() {
                (HxRedirect(redirect_url), "").into_response()
            } else {
                axum::response::Redirect::to(&redirect_url).into_response()
            };
            with_htmx_vary(response)
        }
        Err(e) => {
            audit_admin_failure(action, M::META.model_name, item_id, actor);
            e.into_response()
        }
    }
}

/// Append an operation to the admin log without failing an already-successful
/// mutation when the history store is unavailable.
async fn record_history(
    state: &AppState,
    history: Option<&dyn AdminHistory>,
    entry: NewAdminLogEntry<'_>,
) {
    let Some(history) = history else {
        return;
    };
    if let Err(error) = history.record(state, entry).await {
        tracing::error!(error = %error, "failed to record admin history");
    }
}

#[allow(clippy::too_many_arguments)]
/// Delete an admin item.
pub async fn admin_item_delete<M: AdminCrudModule>(
    _access: AdminDeleteAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    actor: AdminActor,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    history: Option<Extension<Arc<dyn AdminHistory>>>,
    hx_request: HxRequest,
    CsrfProtectedForm(_form): CsrfProtectedForm<CsrfForm>,
) -> Response {
    if !M::supports_delete() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Err(error) = M::authorize_delete(&state, actor, &item_id).await {
        audit_admin_denied("admin.delete", M::META.model_name, Some(&item_id), actor);
        return error.into_response();
    }
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    match M::delete(&state, &item_id).await {
        Ok(item) => {
            record_history(
                &state,
                history
                    .as_ref()
                    .map(|Extension(history)| history.as_ref() as &dyn AdminHistory),
                NewAdminLogEntry {
                    actor,
                    model_name: M::META.model_name,
                    object_id: Some(&item_id),
                    object_repr: &item,
                    action: AdminAction::Deletion,
                },
            )
            .await;
            audit_admin_success("admin.delete", M::META.model_name, Some(&item_id), actor);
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
                reverse_url(
                    &state,
                    &route_names::changelist(M::META.model_name),
                    UrlArgs::new(),
                )
            });
            let response = if hx_request.0 {
                (HxRedirect(redirect_url), "").into_response()
            } else {
                axum::response::Redirect::to(&redirect_url).into_response()
            };
            with_htmx_vary(response)
        }
        Err(e) => {
            audit_admin_failure("admin.delete", M::META.model_name, Some(&item_id), actor);
            e.into_response()
        }
    }
}

#[allow(clippy::too_many_arguments)]
/// Handle the create form submission.
pub async fn admin_item_add_post<M: AdminCrudModule>(
    AdminAddAccess { can_change, .. }: AdminAddAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    actor: AdminActor,
    RawQuery(raw_query): RawQuery,
    history: Option<Extension<Arc<dyn AdminHistory>>>,
    hx_request: HxRequest,
    hx_boosted: HxBoosted,
    hx_target: HxTarget,
    AdminFormSubmission {
        form,
        action: save_action,
    }: AdminFormSubmission<M::AddForm>,
) -> Response {
    let htmx = HtmxRequestInfo::from_extractors(hx_request, hx_boosted, hx_target);
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    submit_admin_form::<M, M::AddForm>(
        &state,
        meta,
        &session,
        actor,
        None,
        false,
        form,
        next.as_deref(),
        history.map(|Extension(history)| history),
        &htmx,
        save_action,
        can_change,
        true,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
/// Handle the edit form submission.
pub async fn admin_item_edit_post<M: AdminCrudModule>(
    AdminChangeAccess { can_add, .. }: AdminChangeAccess<M>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    actor: AdminActor,
    Path(item_id): Path<String>,
    RawQuery(raw_query): RawQuery,
    history: Option<Extension<Arc<dyn AdminHistory>>>,
    hx_request: HxRequest,
    hx_boosted: HxBoosted,
    hx_target: HxTarget,
    AdminFormSubmission {
        form,
        action: save_action,
    }: AdminFormSubmission<M::EditForm>,
) -> Response {
    let htmx = HtmxRequestInfo::from_extractors(hx_request, hx_boosted, hx_target);
    let requested_next = next_param(raw_query.as_deref());
    let next = valid_next(&state, requested_next.as_deref());
    submit_admin_form::<M, M::EditForm>(
        &state,
        meta,
        &session,
        actor,
        Some(&item_id),
        true,
        form,
        next.as_deref(),
        history.map(|Extension(history)| history),
        &htmx,
        save_action,
        true,
        can_add,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::valid_next_value;

    #[test]
    fn next_values_must_stay_beneath_the_admin_url() {
        assert!(valid_next_value("/admin", "/admin/group/").is_some());
        assert!(valid_next_value("/admin", "/admin/group/?sort=name&q=Editors").is_some());
        assert!(valid_next_value("/admin", "/admin/group/?q=%25").is_some());
        assert!(valid_next_value("/admin", "/admin/group/?q=..").is_some());

        assert!(valid_next_value("/admin", "//evil.example/steal").is_none());
        assert!(valid_next_value("/admin", "https://evil.example/steal").is_none());
        assert!(valid_next_value("/admin", "/admin/../evil").is_none());
        assert!(valid_next_value("/admin", "/admin/%2e%2e/evil").is_none());
        assert!(valid_next_value("/admin", "/admin/%252e%252e/auth/logout").is_none());
        assert!(valid_next_value("/admin", "/admin/%252f%252fevil.example").is_none());
        assert!(valid_next_value("/admin", "/admin/%255c%255cevil.example").is_none());
        assert!(valid_next_value("/admin", "/admin/%0d%0aX").is_none());
        assert!(valid_next_value("/admin", "/other/").is_none());
    }

    #[test]
    fn next_values_are_length_limited() {
        let long = format!("/admin/group/?q={}", "a".repeat(3_000));
        assert!(valid_next_value("/admin", &long).is_none());
    }
}
