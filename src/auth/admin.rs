use std::str::FromStr;

use axum::extract::Request;
use serde_json::Value;

use crate::auth::forms::{AdminUserFormEdit, AdminUserFormNew};
use crate::core::admin::module::FormSource;
use crate::core::admin::{errors::AdminError, module::AdminModule};
use crate::core::forms::LahakForm;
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

    fn get_list_columns(&self) -> &'static [&'static str] {
        &["username", "email", "is_admin", "is_superuser", "is_active"]
    }

    async fn get_list(
        &self,
        state: &AppState,
        _request: &Request,
    ) -> Result<Vec<Value>, AdminError> {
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

    async fn get_add_form(
        &self,
        source: FormSource<'_>,
    ) -> Result<Option<Box<dyn LahakForm>>, AdminError> {
        let form: Option<Box<dyn LahakForm>> = match source {
            FormSource::Empty => Some(Box::new(AdminUserFormNew::default())),
            FormSource::FromRequest(form_data) => {
                let form: AdminUserFormNew = serde_urlencoded::from_bytes(form_data)
                    .map_err(|e| AdminError::FormError(e.to_string()))?;
                Some(Box::new(form))
            }
            _ => return Err(AdminError::FormError("Should not get here".into())),
        };

        Ok(form)
    }

    async fn get_form(
        &self,
        source: FormSource<'_>,
    ) -> Result<Option<Box<dyn LahakForm>>, AdminError> {
        let form: Option<Box<dyn LahakForm>> = match source {
            FormSource::Empty => return Err(AdminError::FormError("Should not get here".into())),
            FormSource::FromRequest(form_data) => {
                let form: AdminUserFormEdit = serde_urlencoded::from_bytes(form_data)
                    .map_err(|e| AdminError::FormError(e.to_string()))?;
                Some(Box::new(form))
            }
            FormSource::FromInstance { id, state } => {
                let user: UserInAdminList = sqlx::query_as::<_, UserInAdminList>(
                        "SELECT id, username, email, is_admin, is_superuser, is_active FROM users WHERE id = $1",
                    )
                    .bind(uuid::Uuid::from_str(id)?)
                    .fetch_one(&state.db_pool)
                    .await?;
                let form: AdminUserFormEdit = serde_json::from_value(serde_json::to_value(user)?)?;
                Some(Box::new(form))
            }
        };

        Ok(form)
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

    fn get_list_columns(&self) -> &'static [&'static str] {
        &["name"]
    }

    async fn get_list(
        &self,
        state: &AppState,
        _request: &Request,
    ) -> Result<Vec<Value>, AdminError> {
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
