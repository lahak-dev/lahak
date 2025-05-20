use axum::extract::Request;
use serde_json::Value;

use crate::core::admin::{errors::AdminError, module::AdminModule};
use crate::core::state::AppState;

use super::models::{GroupInAdminList, UserInAdminList};

pub(crate) struct UserAdmin {}

#[async_trait::async_trait]
impl AdminModule for UserAdmin {
    fn get_group_title(&self) -> &'static str {
        "authentication-and-permissions"
    }
    fn get_verbose_name(&self) -> &'static str {
        "User"
    }
    fn get_verbose_name_plural(&self) -> &'static str {
        "Users"
    }
    fn get_model_name(&self) -> &'static str {
        "user"
    }

    fn get_columns(&self) -> &'static [&'static str] {
        &["username", "email", "is_admin", "is_superuser", "is_active"]
    }

    async fn get_list(
        &self,
        state: &AppState,
        _request: &Request,
    ) -> Result<Vec<Value>, AdminError> {
        let conn = state.db_pool.get().await?;

        let rows: Vec<Value> = conn
            .query(
                "SELECT id, username, email, is_admin, is_superuser, is_active FROM users ORDER BY username",
                &[],
            )
            .await?
            .into_iter()
            .map(|row| serde_json::to_value(UserInAdminList::from(row)).unwrap())
            .collect();

        Ok(rows)
    }
}

pub(crate) struct GroupAdmin {}

#[async_trait::async_trait]
impl AdminModule for GroupAdmin {
    fn get_group_title(&self) -> &'static str {
        "authentication-and-permissions"
    }
    fn get_verbose_name(&self) -> &'static str {
        "Group"
    }
    fn get_verbose_name_plural(&self) -> &'static str {
        "Groups"
    }

    fn get_model_name(&self) -> &'static str {
        "group"
    }

    fn get_columns(&self) -> &'static [&'static str] {
        &["name"]
    }

    async fn get_list(
        &self,
        state: &AppState,
        _request: &Request,
    ) -> Result<Vec<Value>, AdminError> {
        let conn = state.db_pool.get().await?;

        let rows: Vec<Value> = conn
            .query("SELECT id, name from groups ORDER BY name", &[])
            .await?
            .into_iter()
            .map(|row| serde_json::to_value(GroupInAdminList::from(row)).unwrap())
            .collect();

        Ok(rows)
    }
}
