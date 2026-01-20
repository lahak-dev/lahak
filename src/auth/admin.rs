use axum::extract::Request;
use serde_json::Value;

use crate::auth::forms::AdminUserForm;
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

    fn create_form(&self) -> Option<Box<dyn LahakForm>> {
        Some(Box::new(AdminUserForm::default()))
    }

    async fn process_form_data(
        &self,
        form_data: &[u8],
    ) -> Result<Option<Box<dyn LahakForm>>, AdminError> {
        let form = AdminUserForm::from_form_bytes(form_data)
            .map_err(|e| AdminError::FormError(e.to_string()))?;
        Ok(Some(Box::new(form)))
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
