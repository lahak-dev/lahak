use std::str::FromStr;
use std::sync::Arc;

use askama::Template;
use axum::extract::Request;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Redirect, Response};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Extension,
};
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::admin::forms::{
    AdminGroupForm, AdminUserFormEdit, AdminUserFormNew, AdminUserPasswordForm,
};
use crate::models::User;
use lahak_admin::admin::errors::AdminError;
use lahak_admin::admin::extractors::AdminChangeAccess;
use lahak_admin::admin::history::{AdminAction, AdminHistory, NewAdminLogEntry};
use lahak_admin::admin::list::{
    AdminListConfig, AdminListFilter, DateBucket, DateHierarchyOptions, DateSelection,
    FilterOption, ListFilterValue, ListOrder, ListPage, ListQuery,
};
use lahak_admin::admin::module::{AdminCrudModule, AdminFieldset, AdminForm, AdminSubmitResult};
use lahak_admin::admin::reverse_url;
use lahak_admin::admin::route_names;
use lahak_core::admin::{
    admin_route_name, audit_admin_denied, audit_admin_failure, audit_admin_success, AdminActor,
    AdminMeta,
};
use lahak_core::extractors::{CsrfProtectedForm, TemplateMeta};
use lahak_core::forms::Choices;
use lahak_core::forms::{CsrfProtected, LahakForm};
use lahak_core::i18n;
use lahak_core::i18n_args;
use lahak_core::messages::{add_message, MessageLevel};
use lahak_core::state::AppState;
use lahak_core::urls::{self, NamedRoute, UrlArgs};
use time::macros::format_description;
use tower_sessions::Session;

use crate::admin::models::{GroupInAdminList, UserAdminEdit, UserInAdminList, UserPasswordHeader};

fn database_error(error: sqlx::Error) -> AdminError {
    match error {
        sqlx::Error::RowNotFound => AdminError::NotFound,
        other => AdminError::internal(other),
    }
}

fn invalid_id(error: uuid::Error) -> AdminError {
    AdminError::bad_request(format!("invalid id: {error}"))
}

fn order_by(ordering: &[ListOrder], columns: &[(&str, &str)]) -> String {
    let mut parts = Vec::new();
    for order in ordering {
        if let Some((_, sql)) = columns
            .iter()
            .find(|(key, _)| *key == order.column.as_str())
        {
            let direction = if order.descending { "DESC" } else { "ASC" };
            parts.push(format!("{sql} {direction}"));
        }
    }
    if !ordering.iter().any(|order| {
        columns
            .iter()
            .any(|(key, sql)| *key == order.column.as_str() && *sql == "id")
    }) {
        parts.push("id ASC".to_owned());
    }
    parts.join(", ")
}

fn like_pattern(value: &str) -> String {
    let mut pattern = String::with_capacity(value.len() + 2);
    pattern.push('%');
    for ch in value.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

fn apply_search(
    builder: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    search: Option<&str>,
    columns: &[&str],
) {
    let Some(search) = search else {
        return;
    };
    let pattern = like_pattern(search);
    builder.push(" AND (");
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            builder.push(" OR ");
        }
        builder
            .push(*column)
            .push(" ILIKE ")
            .push_bind(pattern.clone());
    }
    builder.push(")");
}

fn parse_bool_filter(value: &str) -> Result<bool, AdminError> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(AdminError::bad_request("invalid boolean filter value")),
    }
}

fn apply_user_filters(
    builder: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    filters: &[ListFilterValue],
) -> Result<(), AdminError> {
    for filter in filters {
        match filter.key.as_str() {
            "is_admin" => {
                builder
                    .push(" AND is_admin = ")
                    .push_bind(parse_bool_filter(&filter.value)?);
            }
            "is_superuser" => {
                builder
                    .push(" AND is_superuser = ")
                    .push_bind(parse_bool_filter(&filter.value)?);
            }
            "is_active" => {
                builder
                    .push(" AND is_active = ")
                    .push_bind(parse_bool_filter(&filter.value)?);
            }
            "group" => {
                let group_id = uuid::Uuid::from_str(&filter.value).map_err(invalid_id)?;
                builder
                    .push(
                        " AND EXISTS (SELECT 1 FROM lahak_users_groups ug \
                         WHERE ug.user_id = lahak_users.id AND ug.group_id = ",
                    )
                    .push_bind(group_id)
                    .push(")");
            }
            _ => {}
        }
    }
    Ok(())
}

fn apply_date_filter(
    builder: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    date: Option<&DateSelection>,
) -> Result<(), AdminError> {
    let Some(date) = date else {
        return Ok(());
    };

    let some_date = || AdminError::bad_request("invalid date hierarchy value");
    let month = time::Month::try_from(date.month.unwrap_or(1)).map_err(|_| some_date())?;
    let start = time::Date::from_calendar_date(date.year, month, date.day.unwrap_or(1))
        .map_err(|_| some_date())?;
    let end = if date.day.is_some() {
        start.next_day().ok_or_else(some_date)?
    } else if let Some(month) = date.month {
        let (year, month) = if month == 12 {
            (date.year.checked_add(1).ok_or_else(some_date)?, 1)
        } else {
            (date.year, month + 1)
        };
        let month = time::Month::try_from(month).map_err(|_| some_date())?;
        time::Date::from_calendar_date(year, month, 1).map_err(|_| some_date())?
    } else {
        let year = date.year.checked_add(1).ok_or_else(some_date)?;
        time::Date::from_calendar_date(year, time::Month::January, 1).map_err(|_| some_date())?
    };

    builder
        .push(" AND created_at >= ")
        .push_bind(start)
        .push(" AND created_at < ")
        .push_bind(end);
    Ok(())
}

/// Count every row in a table when the list has active constraints.
///
/// The result is used for the Django-style "N results (M total)" summary. An
/// unfiltered list already knows its full count, so skip the extra query.
async fn unfiltered_total(
    state: &AppState,
    query: &ListQuery,
    table: &'static str,
) -> Result<Option<usize>, AdminError> {
    if query.filters.is_empty() && query.date.is_none() && query.search.is_none() {
        return Ok(None);
    }

    let mut builder = sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT COUNT(*) FROM ");
    builder.push(table);
    let count: i64 = builder
        .build_query_scalar()
        .fetch_one(&state.db_pool)
        .await
        .map_err(database_error)?;
    Ok(Some(usize::try_from(count).unwrap_or(usize::MAX)))
}

pub(crate) struct UserAdmin {}

const USER_META: AdminMeta = AdminMeta::new(
    "user",
    "User",
    "Users",
    "authentication-and-permissions",
    &[
        "username",
        "email",
        "first_name",
        "last_name",
        "is_admin",
        "is_superuser",
        "is_active",
    ],
);

const USER_LIST: AdminListConfig = AdminListConfig::new()
    // Boolean columns are better exposed as filters than as sort keys.
    .sortable(&["username", "email", "first_name", "last_name"])
    .default_ordering(&["username"])
    .filters(&[
        AdminListFilter::boolean("is_admin"),
        AdminListFilter::boolean("is_superuser"),
        AdminListFilter::boolean("is_active"),
        AdminListFilter::dynamic("group").title("Group"),
    ])
    .date_hierarchy("created_at")
    .search(&["username", "first_name", "last_name", "email"]);

/// Django-style sections for the user edit form.
const USER_EDIT_FIELDSETS: &[AdminFieldset] = &[
    AdminFieldset::new(None).fields(&["username", "password_display"]),
    AdminFieldset::new(Some("personal-info")).fields(&["first_name", "last_name", "email"]),
    AdminFieldset::new(Some("permissions")).fields(&[
        "is_active",
        "is_admin",
        "is_superuser",
        "groups",
        "user_permissions",
    ]),
    AdminFieldset::new(Some("important-dates"))
        .fields(&["last_login_display", "date_joined_display"]),
];

#[async_trait::async_trait]
impl AdminCrudModule for UserAdmin {
    const META: &'static AdminMeta = &USER_META;
    const LIST: AdminListConfig = USER_LIST;
    type AddForm = AdminUserFormNew;
    type EditForm = AdminUserFormEdit;

    fn get_extra_routes() -> axum::Router<AppState> {
        axum::Router::new().route(
            "/{item_id}/change-password",
            get(change_password).post(do_change_password),
        )
    }

    fn named_routes() -> Vec<NamedRoute> {
        vec![NamedRoute::new(
            "change_password",
            "/{item_id}/change-password",
        )]
    }

    fn fieldsets(is_add: bool) -> &'static [AdminFieldset] {
        if is_add {
            &[]
        } else {
            USER_EDIT_FIELDSETS
        }
    }

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &Request,
    ) -> Result<ListPage, AdminError> {
        let mut count_builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "SELECT COUNT(*) FROM lahak_users WHERE TRUE",
        );
        apply_user_filters(&mut count_builder, &query.filters)?;
        apply_date_filter(&mut count_builder, query.date.as_ref())?;
        apply_search(
            &mut count_builder,
            query.search.as_deref(),
            &["username", "first_name", "last_name", "email"],
        );
        let total: i64 = count_builder
            .build_query_scalar()
            .fetch_one(&state.db_pool)
            .await
            .map_err(database_error)?;
        let total = usize::try_from(total).unwrap_or(usize::MAX);
        let full_total = unfiltered_total(state, query, "lahak_users")
            .await?
            .unwrap_or(total);
        let offset = query.offset().min(total);
        if offset >= total {
            return Ok(ListPage::new(Vec::new(), total).with_full_total(full_total));
        }

        let mut builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "SELECT id, username, email, first_name, last_name, is_admin, is_superuser, is_active \
             FROM lahak_users WHERE TRUE",
        );
        apply_user_filters(&mut builder, &query.filters)?;
        apply_date_filter(&mut builder, query.date.as_ref())?;
        apply_search(
            &mut builder,
            query.search.as_deref(),
            &["username", "first_name", "last_name", "email"],
        );
        builder.push(" ORDER BY ").push(order_by(
            &query.ordering,
            &[
                ("username", "username"),
                ("email", "email"),
                ("first_name", "first_name"),
                ("last_name", "last_name"),
            ],
        ));
        builder.push(" LIMIT ").push_bind(query.per_page as i64);
        builder
            .push(" OFFSET ")
            .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));

        let rows: Vec<Value> = builder
            .build_query_as::<UserInAdminList>()
            .fetch_all(&state.db_pool)
            .await
            .map_err(database_error)?
            .into_iter()
            .map(|row| serde_json::to_value(row).unwrap())
            .collect();

        Ok(ListPage::new(rows, total).with_full_total(full_total))
    }

    async fn get_list_filter_options(
        state: &AppState,
        filter: &'static AdminListFilter,
        _request: &Parts,
    ) -> Result<Vec<FilterOption>, AdminError> {
        match filter.key {
            "group" => Ok(sqlx::query_as::<_, (uuid::Uuid, String)>(
                "SELECT id, name FROM lahak_groups ORDER BY name",
            )
            .fetch_all(&state.db_pool)
            .await
            .map_err(database_error)?
            .into_iter()
            .map(|(id, name)| FilterOption::text(id.to_string(), name))
            .collect()),
            _ => Ok(Vec::new()),
        }
    }

    async fn get_date_hierarchy(
        state: &AppState,
        _field: &'static str,
        selection: Option<&DateSelection>,
        _request: &Parts,
    ) -> Result<DateHierarchyOptions, AdminError> {
        let years: Vec<i32> = sqlx::query_scalar(
            "SELECT DISTINCT EXTRACT(YEAR FROM created_at)::int AS year
             FROM lahak_users
             ORDER BY year DESC",
        )
        .fetch_all(&state.db_pool)
        .await
        .map_err(database_error)?;

        let mut options = DateHierarchyOptions {
            years: years
                .into_iter()
                .map(|year| DateBucket::new(DateSelection::year(year), year.to_string()))
                .collect(),
            ..DateHierarchyOptions::default()
        };

        let Some(selection) = selection else {
            return Ok(options);
        };

        let year = selection.year;
        let months: Vec<i32> = sqlx::query_scalar(
            "SELECT DISTINCT EXTRACT(MONTH FROM created_at)::int
             FROM lahak_users
             WHERE EXTRACT(YEAR FROM created_at) = $1
             ORDER BY 1",
        )
        .bind(year)
        .fetch_all(&state.db_pool)
        .await
        .map_err(database_error)?;
        options.months = months
            .into_iter()
            .map(|month| {
                DateBucket::new(
                    DateSelection::month(year, month as u8),
                    format!("{year}-{month:02}"),
                )
            })
            .collect();

        if let Some(month) = selection.month {
            let days: Vec<i32> = sqlx::query_scalar(
                "SELECT DISTINCT EXTRACT(DAY FROM created_at)::int
                 FROM lahak_users
                 WHERE EXTRACT(YEAR FROM created_at) = $1
                   AND EXTRACT(MONTH FROM created_at) = $2
                 ORDER BY 1",
            )
            .bind(year)
            .bind(month as i32)
            .fetch_all(&state.db_pool)
            .await
            .map_err(database_error)?;
            options.days = days
                .into_iter()
                .map(|day| {
                    DateBucket::new(
                        DateSelection::day(year, month, day as u8),
                        format!("{year}-{month:02}-{day:02}"),
                    )
                })
                .collect();
        }

        Ok(options)
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(AdminUserFormNew::default()))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let user: UserAdminEdit = sqlx::query_as(
            "SELECT id, username, email, first_name, last_name, is_admin, is_superuser, \
             is_active, last_login, created_at FROM lahak_users WHERE id = $1",
        )
        .bind(user_id)
        .fetch_one(&state.db_pool)
        .await
        .map_err(database_error)?;
        let mut form = AdminUserFormEdit {
            username: user.username,
            email: user.email,
            first_name: user.first_name,
            last_name: user.last_name,
            is_admin: user.is_admin,
            is_superuser: user.is_superuser,
            is_active: user.is_active,
            ..AdminUserFormEdit::default()
        };
        form.group_options = Choices::new(group_options(state).await?);
        form.permission_options = Choices::new(permission_options(state).await?);
        form.groups = user_group_ids(state, user.id).await?;
        form.user_permissions = user_permission_names(state, user.id).await?;
        populate_user_displays(&mut form, state, user.id, user.last_login, user.created_at);
        Ok(Some(form))
    }

    async fn authorize_edit(
        state: &AppState,
        actor: AdminActor,
        id: &str,
    ) -> Result<(), AdminError> {
        if actor.is_superuser {
            return Ok(());
        }

        let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let is_superuser: bool =
            sqlx::query_scalar("SELECT is_superuser FROM lahak_users WHERE id = $1")
                .bind(user_id)
                .fetch_one(&state.db_pool)
                .await
                .map_err(database_error)?;

        if is_superuser {
            return Err(AdminError::forbidden(
                "only superusers can manage superuser accounts",
            ));
        }

        Ok(())
    }

    async fn authorize_delete(
        state: &AppState,
        actor: AdminActor,
        id: &str,
    ) -> Result<(), AdminError> {
        let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let (is_admin, is_superuser): (bool, bool) =
            sqlx::query_as("SELECT is_admin, is_superuser FROM lahak_users WHERE id = $1")
                .bind(user_id)
                .fetch_one(&state.db_pool)
                .await
                .map_err(database_error)?;

        if (is_admin || is_superuser) && !actor.is_superuser {
            return Err(AdminError::forbidden(
                "only superusers can delete administrator accounts",
            ));
        }

        if is_superuser {
            let remaining: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM lahak_users WHERE is_superuser")
                    .fetch_one(&state.db_pool)
                    .await
                    .map_err(database_error)?;
            if remaining <= 1 {
                return Err(AdminError::bad_request("cannot delete the last superuser"));
            }
        }

        Ok(())
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let mut tx = state.db_pool.begin().await.map_err(database_error)?;
        let username: String =
            sqlx::query_scalar("DELETE FROM lahak_users WHERE id = $1 RETURNING username")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(username)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        Ok(
            sqlx::query_scalar("SELECT username FROM lahak_users WHERE id = $1")
                .bind(user_id)
                .fetch_one(&state.db_pool)
                .await
                .map_err(database_error)?,
        )
    }
}

#[derive(Template, TemplateResponse)]
#[template(path = "admin/change_password.html")]
struct ChangePasswordTemplate {
    meta: TemplateMeta,
    form: AdminUserPasswordForm,
    user: UserPasswordHeader,
    breadcrumbs: Vec<(String, String)>,
    authentication_token: String,
}

fn password_breadcrumbs(
    meta: &TemplateMeta,
    state: &AppState,
    item_id: &str,
    username: &str,
) -> Vec<(String, String)> {
    let admin_url = reverse_url(state, route_names::index(), UrlArgs::new());
    let list_url = reverse_url(state, &route_names::changelist("user"), UrlArgs::new());
    let item_url = reverse_url(
        state,
        &route_names::change("user"),
        UrlArgs::new().insert("item_id", item_id),
    );
    let password_url = reverse_url(
        state,
        &admin_route_name("user", "change_password"),
        UrlArgs::new().insert("item_id", item_id),
    );
    vec![
        (admin_url, meta.fluent("admin")),
        (list_url, meta.fluent("Users")),
        (item_url, username.to_owned()),
        (password_url, meta.fluent("change-password")),
    ]
}

fn display_datetime(value: Option<time::OffsetDateTime>) -> String {
    const FORMAT: &[time::format_description::FormatItem<'static>] =
        format_description!("[year]-[month]-[day] [hour]:[minute]");
    value
        .and_then(|value| value.format(FORMAT).ok())
        .unwrap_or_else(|| "—".to_owned())
}

/// Fill the read-only fields shown on the edit form.
fn populate_user_displays(
    form: &mut AdminUserFormEdit,
    state: &AppState,
    user_id: uuid::Uuid,
    last_login: Option<time::OffsetDateTime>,
    created_at: time::OffsetDateTime,
) {
    form.password_display = "********".to_owned();
    form.password_change_url = reverse_url(
        state,
        &admin_route_name("user", "change_password"),
        UrlArgs::new().insert("item_id", user_id),
    );
    form.last_login_display = display_datetime(last_login);
    form.date_joined_display = display_datetime(Some(created_at));
}

async fn get_user_for_password(
    state: &AppState,
    item_id: &str,
) -> Result<UserPasswordHeader, StatusCode> {
    let user_id = uuid::Uuid::from_str(item_id).map_err(|_| StatusCode::NOT_FOUND)?;
    sqlx::query_as("SELECT username, email, is_admin, is_superuser FROM lahak_users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&state.db_pool)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)
}

fn can_manage_password(actor: AdminActor, user: &UserPasswordHeader) -> bool {
    actor.is_superuser || (!user.is_admin && !user.is_superuser)
}

async fn change_password(
    _access: AdminChangeAccess<UserAdmin>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    actor: AdminActor,
    Path(item_id): Path<String>,
    token: axum_csrf::CsrfToken,
) -> Response {
    let user = match get_user_for_password(&state, &item_id).await {
        Ok(user) => user,
        Err(status) => return status.into_response(),
    };
    if !can_manage_password(actor, &user) {
        audit_admin_denied("admin.password_change_view", "user", Some(&item_id), actor);
        return StatusCode::FORBIDDEN.into_response();
    }
    let breadcrumbs = password_breadcrumbs(&meta, &state, &item_id, &user.username);
    let template = ChangePasswordTemplate {
        meta,
        form: AdminUserPasswordForm::default(),
        user,
        breadcrumbs,
        authentication_token: token.authenticity_token().unwrap(),
    };
    (token, template).into_response()
}

#[allow(clippy::too_many_arguments)]
async fn do_change_password(
    _access: AdminChangeAccess<UserAdmin>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    actor: AdminActor,
    Path(item_id): Path<String>,
    history: Option<Extension<Arc<dyn AdminHistory>>>,
    CsrfProtectedForm(mut form): CsrfProtectedForm<AdminUserPasswordForm>,
) -> Response {
    let user = match get_user_for_password(&state, &item_id).await {
        Ok(user) => user,
        Err(status) => return status.into_response(),
    };
    if !can_manage_password(actor, &user) {
        audit_admin_denied("admin.password_change", "user", Some(&item_id), actor);
        return StatusCode::FORBIDDEN.into_response();
    }
    if !form.is_valid() {
        let authentication_token = form.authentication_token().to_owned();
        let template = ChangePasswordTemplate {
            breadcrumbs: password_breadcrumbs(&meta, &state, &item_id, &user.username),
            meta,
            form,
            user,
            authentication_token,
        };
        return template.into_response();
    }

    let user_id = match uuid::Uuid::from_str(&item_id) {
        Ok(id) => id,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    if User::set_password(&state.db_pool, user_id, &form.password)
        .await
        .is_err()
    {
        audit_admin_failure("admin.password_change", "user", Some(&item_id), actor);
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if let Some(Extension(history)) = history {
        if let Err(error) = history
            .record(
                &state,
                NewAdminLogEntry {
                    actor,
                    model_name: "user",
                    object_id: Some(&item_id),
                    object_repr: &user.username,
                    action: AdminAction::Change,
                },
            )
            .await
        {
            tracing::error!(error = %error, "failed to record admin history");
        }
    }
    audit_admin_success("admin.password_change", "user", Some(&item_id), actor);
    add_message(
        &session,
        meta.fluent("password-changed"),
        MessageLevel::Success,
    )
    .await;
    Redirect::to(&reverse_url(
        &state,
        &route_names::change("user"),
        UrlArgs::new().insert("item_id", item_id),
    ))
    .into_response()
}

pub(crate) struct GroupAdmin {}

const GROUP_META: AdminMeta = AdminMeta::new(
    "group",
    "Group",
    "Groups",
    "authentication-and-permissions",
    &["name"],
);

const GROUP_LIST: AdminListConfig = AdminListConfig::new()
    .sortable(&["name"])
    .default_ordering(&["name"])
    .search(&["name"]);

#[async_trait::async_trait]
impl AdminCrudModule for GroupAdmin {
    const META: &'static AdminMeta = &GROUP_META;
    const LIST: AdminListConfig = GROUP_LIST;
    type AddForm = AdminGroupForm;
    type EditForm = AdminGroupForm;

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &Request,
    ) -> Result<ListPage, AdminError> {
        let mut count_builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "SELECT COUNT(*) FROM lahak_groups WHERE TRUE",
        );
        apply_search(&mut count_builder, query.search.as_deref(), &["name"]);
        let total: i64 = count_builder
            .build_query_scalar()
            .fetch_one(&state.db_pool)
            .await
            .map_err(database_error)?;
        let total = usize::try_from(total).unwrap_or(usize::MAX);
        let full_total = unfiltered_total(state, query, "lahak_groups")
            .await?
            .unwrap_or(total);
        let offset = query.offset().min(total);
        if offset >= total {
            return Ok(ListPage::new(Vec::new(), total).with_full_total(full_total));
        }

        let mut builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "SELECT id, name FROM lahak_groups WHERE TRUE",
        );
        apply_search(&mut builder, query.search.as_deref(), &["name"]);
        builder
            .push(" ORDER BY ")
            .push(order_by(&query.ordering, &[("name", "name")]));
        builder.push(" LIMIT ").push_bind(query.per_page as i64);
        builder
            .push(" OFFSET ")
            .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));

        let rows: Vec<Value> = builder
            .build_query_as::<GroupInAdminList>()
            .fetch_all(&state.db_pool)
            .await
            .map_err(database_error)?
            .into_iter()
            .map(|row| serde_json::to_value(row).unwrap())
            .collect();

        Ok(ListPage::new(rows, total).with_full_total(full_total))
    }

    async fn get_add_form(state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(AdminGroupForm {
            permission_options: Choices::new(permission_options(state).await?),
            ..AdminGroupForm::default()
        }))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let group_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let name: String = sqlx::query_scalar("SELECT name FROM lahak_groups WHERE id = $1")
            .bind(group_id)
            .fetch_one(&state.db_pool)
            .await
            .map_err(database_error)?;
        let permissions = sqlx::query_scalar(
            "SELECT lahak_permissions.name
             FROM lahak_groups_permissions
             JOIN lahak_permissions ON lahak_permissions.id = lahak_groups_permissions.permission_id
             WHERE lahak_groups_permissions.group_id = $1
             ORDER BY lahak_permissions.name",
        )
        .bind(group_id)
        .fetch_all(&state.db_pool)
        .await
        .map_err(database_error)?;
        Ok(Some(AdminGroupForm {
            name,
            permissions,
            permission_options: Choices::new(permission_options(state).await?),
            ..AdminGroupForm::default()
        }))
    }

    async fn authorize_edit(
        state: &AppState,
        actor: AdminActor,
        id: &str,
    ) -> Result<(), AdminError> {
        if actor.is_superuser {
            return Ok(());
        }

        let group_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let has_permissions: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM lahak_groups_permissions WHERE group_id = $1
            )",
        )
        .bind(group_id)
        .fetch_one(&state.db_pool)
        .await
        .map_err(database_error)?;

        if has_permissions {
            return Err(AdminError::forbidden(
                "only superusers can manage groups that grant permissions",
            ));
        }

        Ok(())
    }

    async fn authorize_delete(
        state: &AppState,
        actor: AdminActor,
        id: &str,
    ) -> Result<(), AdminError> {
        if actor.is_superuser {
            return Ok(());
        }

        let group_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let has_permissions: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM lahak_groups_permissions WHERE group_id = $1
            )",
        )
        .bind(group_id)
        .fetch_one(&state.db_pool)
        .await
        .map_err(database_error)?;

        if has_permissions {
            return Err(AdminError::forbidden(
                "only superusers can delete groups that grant permissions",
            ));
        }

        Ok(())
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let group_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let mut tx = state.db_pool.begin().await.map_err(database_error)?;
        let name: String =
            sqlx::query_scalar("DELETE FROM lahak_groups WHERE id = $1 RETURNING name")
                .bind(group_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?;
        tx.commit().await.map_err(database_error)?;
        Ok(name)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let group_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        Ok(
            sqlx::query_scalar("SELECT name FROM lahak_groups WHERE id = $1")
                .bind(group_id)
                .fetch_one(&state.db_pool)
                .await
                .map_err(database_error)?,
        )
    }
}

#[async_trait::async_trait]
impl AdminForm for AdminUserFormNew {
    async fn authorize(
        &self,
        _state: &AppState,
        actor: AdminActor,
        _id: Option<&str>,
    ) -> Result<(), AdminError> {
        if actor.is_superuser {
            return Ok(());
        }
        // These flags are not rendered on the add page, but they are decoded
        // so an injected submission is rejected rather than silently ignored.
        if self.is_admin || self.is_superuser {
            return Err(AdminError::forbidden(
                "only superusers can grant admin access",
            ));
        }
        Ok(())
    }

    async fn submit(
        &self,
        state: &AppState,
        _id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        let user = User::create(
            &state.db_pool,
            &self.username,
            &self.email,
            &self.password,
            false,
            false,
            true,
        )
        .await
        .map_err(|e| AdminError::Message(e.to_string()))?;
        Ok(AdminSubmitResult::created(
            user.id.to_string(),
            user.username,
        ))
    }
}

#[async_trait::async_trait]
impl AdminForm for AdminUserFormEdit {
    async fn authorize(
        &self,
        state: &AppState,
        actor: AdminActor,
        id: Option<&str>,
    ) -> Result<(), AdminError> {
        if actor.is_superuser {
            if let Some(id) = id {
                let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
                let (current_superuser, current_active): (bool, bool) =
                    sqlx::query_as("SELECT is_superuser, is_active FROM lahak_users WHERE id = $1")
                        .bind(user_id)
                        .fetch_one(&state.db_pool)
                        .await
                        .map_err(database_error)?;

                if current_superuser && !self.is_superuser {
                    let remaining: i64 =
                        sqlx::query_scalar("SELECT COUNT(*) FROM lahak_users WHERE is_superuser")
                            .fetch_one(&state.db_pool)
                            .await
                            .map_err(database_error)?;
                    if remaining <= 1 {
                        return Err(AdminError::bad_request("cannot remove the last superuser"));
                    }
                }

                if current_superuser && current_active && !self.is_active {
                    let remaining: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM lahak_users WHERE is_superuser AND is_active",
                    )
                    .fetch_one(&state.db_pool)
                    .await
                    .map_err(database_error)?;
                    if remaining <= 1 {
                        return Err(AdminError::bad_request(
                            "cannot deactivate the last active superuser",
                        ));
                    }
                }
            }
            return Ok(());
        }

        let id = id.ok_or_else(|| AdminError::bad_request("Missing id for edit"))?;
        let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let (is_admin, is_superuser): (bool, bool) =
            sqlx::query_as("SELECT is_admin, is_superuser FROM lahak_users WHERE id = $1")
                .bind(user_id)
                .fetch_one(&state.db_pool)
                .await
                .map_err(database_error)?;

        if is_superuser {
            return Err(AdminError::forbidden(
                "only superusers can manage superuser accounts",
            ));
        }
        if self.is_superuser || self.is_admin != is_admin {
            return Err(AdminError::forbidden(
                "only superusers can change administrator access",
            ));
        }

        let current_groups = user_group_ids(state, user_id).await?;
        if groups_have_permissions(state, &current_groups).await?
            || groups_have_permissions(state, &self.groups).await?
        {
            return Err(AdminError::forbidden(
                "only superusers can manage groups that grant permissions",
            ));
        }

        let mut current_permissions = user_permission_names(state, user_id).await?;
        let mut requested_permissions = self.user_permissions.clone();
        current_permissions.sort();
        requested_permissions.sort();
        if current_permissions != requested_permissions {
            return Err(AdminError::forbidden(
                "only superusers can change user permissions",
            ));
        }

        Ok(())
    }

    async fn submit(
        &self,
        state: &AppState,
        id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        let id = id.ok_or_else(|| AdminError::FormError("Missing id for edit".into()))?;
        let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
        let user = User::update(
            &state.db_pool,
            user_id,
            &self.username,
            &self.email,
            &self.first_name,
            &self.last_name,
            self.is_admin,
            self.is_superuser,
            self.is_active,
        )
        .await
        .map_err(|e| AdminError::Message(e.to_string()))?;
        set_user_groups(state, user.id, &self.groups).await?;
        set_user_permissions(state, user.id, &self.user_permissions).await?;
        Ok(AdminSubmitResult::updated(
            user.id.to_string(),
            user.username,
        ))
    }

    async fn prepare(&mut self, state: &AppState, id: Option<&str>) -> Result<(), AdminError> {
        self.group_options = Choices::new(group_options(state).await?);
        self.permission_options = Choices::new(permission_options(state).await?);
        if let Some(id) = id {
            let user_id = uuid::Uuid::from_str(id).map_err(invalid_id)?;
            let (last_login, created_at): (Option<time::OffsetDateTime>, time::OffsetDateTime) =
                sqlx::query_as("SELECT last_login, created_at FROM lahak_users WHERE id = $1")
                    .bind(user_id)
                    .fetch_one(&state.db_pool)
                    .await
                    .map_err(database_error)?;
            populate_user_displays(self, state, user_id, last_login, created_at);
        }
        Ok(())
    }
}

async fn group_options(state: &AppState) -> Result<Vec<(String, String)>, AdminError> {
    sqlx::query_as::<_, (String, String)>("SELECT id::text, name FROM lahak_groups ORDER BY name")
        .fetch_all(&state.db_pool)
        .await
        .map_err(database_error)
}

async fn permission_options(state: &AppState) -> Result<Vec<(String, String)>, AdminError> {
    Ok(
        sqlx::query_scalar::<_, String>("SELECT name FROM lahak_permissions ORDER BY name")
            .fetch_all(&state.db_pool)
            .await
            .map_err(database_error)?
            .into_iter()
            .map(|name| (name.clone(), name))
            .collect(),
    )
}

async fn group_permission_names(
    state: &AppState,
    group_id: uuid::Uuid,
) -> Result<Vec<String>, AdminError> {
    sqlx::query_scalar(
        "SELECT lahak_permissions.name
         FROM lahak_groups_permissions
         JOIN lahak_permissions ON lahak_permissions.id = lahak_groups_permissions.permission_id
         WHERE lahak_groups_permissions.group_id = $1
         ORDER BY lahak_permissions.name",
    )
    .bind(group_id)
    .fetch_all(&state.db_pool)
    .await
    .map_err(database_error)
}

async fn user_group_ids(state: &AppState, user_id: uuid::Uuid) -> Result<Vec<String>, AdminError> {
    sqlx::query_scalar(
        "SELECT group_id::text FROM lahak_users_groups WHERE user_id = $1 ORDER BY group_id",
    )
    .bind(user_id)
    .fetch_all(&state.db_pool)
    .await
    .map_err(database_error)
}

async fn user_permission_names(
    state: &AppState,
    user_id: uuid::Uuid,
) -> Result<Vec<String>, AdminError> {
    sqlx::query_scalar(
        "SELECT lahak_permissions.name
         FROM lahak_user_permissions
         JOIN lahak_permissions ON lahak_permissions.id = lahak_user_permissions.permission_id
         WHERE lahak_user_permissions.user_id = $1
         ORDER BY lahak_permissions.name",
    )
    .bind(user_id)
    .fetch_all(&state.db_pool)
    .await
    .map_err(database_error)
}

async fn groups_have_permissions(state: &AppState, groups: &[String]) -> Result<bool, AdminError> {
    if groups.is_empty() {
        return Ok(false);
    }

    let group_ids = groups
        .iter()
        .map(|id| uuid::Uuid::from_str(id).map_err(invalid_id))
        .collect::<Result<Vec<_>, _>>()?;
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM lahak_groups_permissions WHERE group_id = ANY($1)",
    )
    .bind(&group_ids)
    .fetch_one(&state.db_pool)
    .await
    .map_err(database_error)?;
    Ok(count > 0)
}

async fn replace_group_permissions(
    connection: &mut sqlx::PgConnection,
    group_id: uuid::Uuid,
    permissions: &[String],
) -> Result<(), AdminError> {
    sqlx::query("DELETE FROM lahak_groups_permissions WHERE group_id = $1")
        .bind(group_id)
        .execute(&mut *connection)
        .await
        .map_err(database_error)?;
    sqlx::query(
        "INSERT INTO lahak_groups_permissions (group_id, permission_id)
         SELECT $1, id FROM lahak_permissions WHERE name = ANY($2)
         ON CONFLICT (group_id, permission_id) DO NOTHING",
    )
    .bind(group_id)
    .bind(permissions)
    .execute(&mut *connection)
    .await
    .map_err(database_error)?;
    Ok(())
}

async fn set_user_groups(
    state: &AppState,
    user_id: uuid::Uuid,
    groups: &[String],
) -> Result<(), AdminError> {
    let group_ids = groups
        .iter()
        .map(|id| uuid::Uuid::from_str(id).map_err(invalid_id))
        .collect::<Result<Vec<_>, _>>()?;
    let mut tx = state.db_pool.begin().await.map_err(database_error)?;
    sqlx::query("DELETE FROM lahak_users_groups WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    for group_id in group_ids {
        sqlx::query("INSERT INTO lahak_users_groups (user_id, group_id) VALUES ($1, $2)")
            .bind(user_id)
            .bind(group_id)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    Ok(())
}

async fn set_user_permissions(
    state: &AppState,
    user_id: uuid::Uuid,
    permissions: &[String],
) -> Result<(), AdminError> {
    let mut tx = state.db_pool.begin().await.map_err(database_error)?;
    sqlx::query("DELETE FROM lahak_user_permissions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    sqlx::query(
        "INSERT INTO lahak_user_permissions (user_id, permission_id)
         SELECT $1, id FROM lahak_permissions WHERE name = ANY($2)
         ON CONFLICT (user_id, permission_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(permissions)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    tx.commit().await.map_err(database_error)?;
    Ok(())
}

#[async_trait::async_trait]
impl AdminForm for AdminGroupForm {
    async fn authorize(
        &self,
        state: &AppState,
        actor: AdminActor,
        id: Option<&str>,
    ) -> Result<(), AdminError> {
        if actor.is_superuser {
            return Ok(());
        }

        let existing = match id {
            Some(id) => {
                group_permission_names(state, uuid::Uuid::from_str(id).map_err(invalid_id)?).await?
            }
            None => Vec::new(),
        };

        let mut existing = existing;
        let mut requested = self.permissions.clone();
        existing.sort();
        requested.sort();

        if existing != requested {
            return Err(AdminError::forbidden(
                "only superusers can change group permissions",
            ));
        }

        Ok(())
    }

    async fn submit(
        &self,
        state: &AppState,
        id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        let mut tx = state.db_pool.begin().await.map_err(database_error)?;
        let (group_id, name): (uuid::Uuid, String) = if let Some(id) = id {
            sqlx::query_as("UPDATE lahak_groups SET name = $1 WHERE id = $2 RETURNING id, name")
                .bind(self.name.trim())
                .bind(uuid::Uuid::from_str(id).map_err(invalid_id)?)
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?
        } else {
            sqlx::query_as("INSERT INTO lahak_groups (name) VALUES ($1) RETURNING id, name")
                .bind(self.name.trim())
                .fetch_one(&mut *tx)
                .await
                .map_err(database_error)?
        };
        replace_group_permissions(&mut tx, group_id, &self.permissions).await?;
        tx.commit().await.map_err(database_error)?;
        Ok(AdminSubmitResult {
            object_id: Some(group_id.to_string()),
            object_repr: name,
        })
    }

    async fn prepare(&mut self, state: &AppState, _id: Option<&str>) -> Result<(), AdminError> {
        self.permission_options = Choices::new(permission_options(state).await?);
        Ok(())
    }
}
