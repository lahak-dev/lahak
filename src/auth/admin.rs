use std::str::FromStr;

use axum::extract::Request;
use serde_json::Value;

use crate::auth::forms::{AdminUserFormEdit, AdminUserFormNew};
use crate::auth::models::User;
use crate::core::admin::errors::AdminError;
use crate::core::admin::module::{AdminForm, AdminMeta, AdminModule, NoAdminForm};
use crate::core::state::AppState;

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

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(AdminUserFormNew::default()))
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
        let form: AdminUserFormEdit = serde_json::from_value(serde_json::to_value(user)?)?;
        Ok(Some(form))
    }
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
    type AddForm = NoAdminForm;
    type EditForm = NoAdminForm;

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
}

#[async_trait::async_trait]
impl AdminForm for AdminUserFormNew {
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
        Ok(user.username)
    }
}

#[async_trait::async_trait]
impl AdminForm for AdminUserFormEdit {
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
        Ok(user.username)
    }
}
