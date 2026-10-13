use std::str::FromStr;

use askama::Template;
use axum::extract::Request;
use axum::response::{IntoResponse, Redirect, Response};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Form,
};
use lahak_derive::TemplateResponse;
use serde_json::Value;

use crate::auth::forms::{AdminUserFormEdit, AdminUserFormNew};
use crate::auth::models::User;
use crate::core::admin::errors::AdminError;
use crate::core::admin::extractors::AdminChangeAccess;
use crate::core::admin::module::{AdminForm, AdminFormAction, AdminMeta, AdminModule};
use crate::core::extractors::TemplateMeta;
use crate::core::forms::LahakForm;
use crate::core::messages::{add_message, MessageLevel};
use crate::core::state::AppState;
use crate::i18n_args;
use tower_sessions::Session;

use super::forms::{AdminGroupForm, AdminUserPasswordForm};
use super::models::{GroupInAdminList, UserInAdminList};

pub(crate) struct UserAdmin {}

const USER_META: AdminMeta = AdminMeta::new(
    "user",
    "User",
    "Users",
    "authentication-and-permissions",
    &["username", "email", "is_admin", "is_superuser", "is_active"],
);

#[async_trait::async_trait]
impl AdminModule for UserAdmin {
    const META: &'static AdminMeta = &USER_META;
    type AddForm = AdminUserFormNew;
    type EditForm = AdminUserFormEdit;

    fn get_extra_routes() -> axum::Router<AppState> {
        axum::Router::new().route(
            "/{item_id}/change-password",
            get(change_password).post(do_change_password),
        )
    }

    fn get_form_actions(item_id: Option<&str>) -> Vec<AdminFormAction> {
        item_id
            .map(|id| {
                vec![AdminFormAction::new(
                    "change-password",
                    format!("{id}/change-password"),
                )]
            })
            .unwrap_or_default()
    }

    async fn get_list(state: &AppState, _request: &Request) -> Result<Vec<Value>, AdminError> {
        let rows: Vec<Value> = sqlx::query_as::<_, UserInAdminList>(
            "SELECT id, username, email, is_admin, is_superuser, is_active FROM users ORDER BY username",
        )
        .fetch_all(&state.db_pool)
        .await?
        .into_iter()
        .map(|row| serde_json::to_value(row).unwrap())
        .collect();

        Ok(rows)
    }

    async fn get_add_form(state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        let mut form = AdminUserFormNew::default();
        form.group_options = group_options(state).await?;
        Ok(Some(form))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let user: UserInAdminList = sqlx::query_as(
            "SELECT id, username, email, is_admin, is_superuser, is_active FROM users WHERE id = $1",
        )
        .bind(uuid::Uuid::from_str(id)?)
        .fetch_one(&state.db_pool)
        .await?;
        let mut form = AdminUserFormEdit {
            username: user.username,
            email: user.email,
            is_admin: user.is_admin,
            is_superuser: user.is_superuser,
            is_active: user.is_active,
            ..AdminUserFormEdit::default()
        };
        form.group_options = group_options(state).await?;
        form.groups = sqlx::query_scalar(
            "SELECT group_id::text FROM users_groups WHERE user_id = $1 ORDER BY group_id",
        )
        .bind(user.id)
        .fetch_all(&state.db_pool)
        .await?;
        Ok(Some(form))
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let user_id = uuid::Uuid::from_str(id)?;
        let mut tx = state.db_pool.begin().await?;
        let username: String =
            sqlx::query_scalar("DELETE FROM users WHERE id = $1 RETURNING username")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(username)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let user_id = uuid::Uuid::from_str(id)?;
        Ok(
            sqlx::query_scalar("SELECT username FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_one(&state.db_pool)
                .await?,
        )
    }
}

#[derive(Template, TemplateResponse)]
#[template(path = "auth/change_password.html")]
struct ChangePasswordTemplate {
    meta: TemplateMeta,
    form: AdminUserPasswordForm,
    user: UserInAdminList,
    breadcrumbs: Vec<(String, String)>,
    authentication_token: String,
}

fn password_breadcrumbs(
    meta: &TemplateMeta,
    state: &AppState,
    item_id: &str,
) -> Vec<(String, String)> {
    let admin_url = &state.settings.application.admin_url;
    vec![
        (admin_url.clone(), meta.fluent("admin")),
        (format!("{admin_url}/user/"), meta.fluent("Users")),
        (
            format!("{admin_url}/user/{item_id}/change-password"),
            meta.fluent("change-password"),
        ),
    ]
}

async fn get_user_for_password(
    state: &AppState,
    item_id: &str,
) -> Result<UserInAdminList, Response> {
    let user_id =
        uuid::Uuid::from_str(item_id).map_err(|_| StatusCode::NOT_FOUND.into_response())?;
    sqlx::query_as(
        "SELECT id, username, email, is_admin, is_superuser, is_active FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_one(&state.db_pool)
    .await
    .map_err(|_| StatusCode::NOT_FOUND.into_response())
}

async fn change_password(
    _access: AdminChangeAccess<UserAdmin>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(item_id): Path<String>,
    token: axum_csrf::CsrfToken,
) -> Response {
    let user = match get_user_for_password(&state, &item_id).await {
        Ok(user) => user,
        Err(response) => return response,
    };
    let breadcrumbs = password_breadcrumbs(&meta, &state, &item_id);
    let template = ChangePasswordTemplate {
        meta,
        form: AdminUserPasswordForm::default(),
        user,
        breadcrumbs,
        authentication_token: token.authenticity_token().unwrap(),
    };
    (token, template).into_response()
}

async fn do_change_password(
    _access: AdminChangeAccess<UserAdmin>,
    State(state): State<AppState>,
    meta: TemplateMeta,
    session: Session,
    Path(item_id): Path<String>,
    token: axum_csrf::CsrfToken,
    Form(mut form): Form<AdminUserPasswordForm>,
) -> Response {
    if token.verify(&form.authentication_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let user = match get_user_for_password(&state, &item_id).await {
        Ok(user) => user,
        Err(response) => return response,
    };
    if !form.is_valid() {
        let template = ChangePasswordTemplate {
            breadcrumbs: password_breadcrumbs(&meta, &state, &item_id),
            meta,
            form,
            user,
            authentication_token: token.authenticity_token().unwrap(),
        };
        return (token, template).into_response();
    }

    let user_id = match uuid::Uuid::from_str(&item_id) {
        Ok(id) => id,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    if User::set_password(&state.db_pool, user_id, &form.password)
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    add_message(
        &session,
        meta.fluent("password-changed"),
        MessageLevel::Success,
    )
    .await;
    Redirect::to(&format!(
        "{}/user/{item_id}",
        state.settings.application.admin_url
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

#[async_trait::async_trait]
impl AdminModule for GroupAdmin {
    const META: &'static AdminMeta = &GROUP_META;
    type AddForm = AdminGroupForm;
    type EditForm = AdminGroupForm;

    async fn get_list(state: &AppState, _request: &Request) -> Result<Vec<Value>, AdminError> {
        let rows: Vec<Value> =
            sqlx::query_as::<_, GroupInAdminList>("SELECT id, name FROM groups ORDER BY name")
                .fetch_all(&state.db_pool)
                .await?
                .into_iter()
                .map(|row| serde_json::to_value(row).unwrap())
                .collect();

        Ok(rows)
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(AdminGroupForm::default()))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let group_id = uuid::Uuid::from_str(id)?;
        let name: String = sqlx::query_scalar("SELECT name FROM groups WHERE id = $1")
            .bind(group_id)
            .fetch_one(&state.db_pool)
            .await?;
        Ok(Some(AdminGroupForm {
            name,
            ..AdminGroupForm::default()
        }))
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let group_id = uuid::Uuid::from_str(id)?;
        let mut tx = state.db_pool.begin().await?;
        let name: String = sqlx::query_scalar("DELETE FROM groups WHERE id = $1 RETURNING name")
            .bind(group_id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(name)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let group_id = uuid::Uuid::from_str(id)?;
        Ok(sqlx::query_scalar("SELECT name FROM groups WHERE id = $1")
            .bind(group_id)
            .fetch_one(&state.db_pool)
            .await?)
    }
}

#[async_trait::async_trait]
impl AdminForm for AdminUserFormNew {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
    async fn submit(&self, state: &AppState, _id: Option<&str>) -> Result<String, AdminError> {
        let user = User::create(
            &state.db_pool,
            &self.username,
            &self.email,
            &self.password,
            self.is_admin,
            self.is_superuser,
            true,
        )
        .await
        .map_err(|e| AdminError::Message(e.to_string()))?;
        set_user_groups(state, user.id, &self.groups).await?;
        Ok(user.username)
    }

    async fn prepare(&mut self, state: &AppState) -> Result<(), AdminError> {
        self.group_options = group_options(state).await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl AdminForm for AdminUserFormEdit {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
    async fn submit(&self, state: &AppState, id: Option<&str>) -> Result<String, AdminError> {
        let id = id.ok_or_else(|| AdminError::FormError("Missing id for edit".into()))?;
        let user_id = uuid::Uuid::from_str(id)?;
        let user = User::update(
            &state.db_pool,
            user_id,
            &self.username,
            &self.email,
            self.is_admin,
            self.is_superuser,
            self.is_active,
        )
        .await
        .map_err(|e| AdminError::Message(e.to_string()))?;
        set_user_groups(state, user.id, &self.groups).await?;
        Ok(user.username)
    }

    async fn prepare(&mut self, state: &AppState) -> Result<(), AdminError> {
        self.group_options = group_options(state).await?;
        Ok(())
    }
}

async fn group_options(state: &AppState) -> Result<Vec<(String, String)>, AdminError> {
    Ok(
        sqlx::query_as::<_, (String, String)>("SELECT id::text, name FROM groups ORDER BY name")
            .fetch_all(&state.db_pool)
            .await?,
    )
}

async fn set_user_groups(
    state: &AppState,
    user_id: uuid::Uuid,
    groups: &[String],
) -> Result<(), AdminError> {
    let group_ids = groups
        .iter()
        .map(|id| uuid::Uuid::from_str(id))
        .collect::<Result<Vec<_>, _>>()?;
    let mut tx = state.db_pool.begin().await?;
    sqlx::query("DELETE FROM users_groups WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    for group_id in group_ids {
        sqlx::query("INSERT INTO users_groups (user_id, group_id) VALUES ($1, $2)")
            .bind(user_id)
            .bind(group_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[async_trait::async_trait]
impl AdminForm for AdminGroupForm {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
    async fn submit(&self, state: &AppState, id: Option<&str>) -> Result<String, AdminError> {
        let name = self.name.trim();
        if let Some(id) = id {
            let group_id = uuid::Uuid::from_str(id)?;
            Ok(
                sqlx::query_scalar("UPDATE groups SET name = $1 WHERE id = $2 RETURNING name")
                    .bind(name)
                    .bind(group_id)
                    .fetch_one(&state.db_pool)
                    .await?,
            )
        } else {
            Ok(
                sqlx::query_scalar("INSERT INTO groups (name) VALUES ($1) RETURNING name")
                    .bind(name)
                    .fetch_one(&state.db_pool)
                    .await?,
            )
        }
    }
}
