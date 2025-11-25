use std::collections::HashMap;

use axum::extract::Request;
use axum::routing::get;
use axum::Router;
use serde_json::Value;

use crate::core::{forms::LahakForm, state::AppState};

use super::errors::AdminError;
use super::routes::{admin_item_edit, admin_item_new, admin_item_post, admin_list};

#[async_trait::async_trait]
pub trait AdminModule: Send + Sync {
    /// The title to display in the admin site. Will be translated with fluent
    fn get_verbose_name_plural(&self) -> &'static str;

    /// The title to display in the admin site. Will be translated with fluent
    fn get_verbose_name(&self) -> &'static str;

    /// The model name (will be used in URLs, created permission, etc)
    fn get_model_name(&self) -> &'static str;

    /// The group title to display in the admin site.
    /// Models with the same group title will be grouped together.
    /// The group title will be translated with fluent.
    fn get_group_title(&self) -> &'static str;

    /// The column name of the id field for a record.
    fn get_id_column_name(&self) -> &'static str {
        "id"
    }

    /// The columns to display in the admin list view.
    fn get_columns(&self) -> &'static [&'static str];

    /// Index of the columns displaying link to the item
    fn get_link_column_indexes(&self) -> Vec<usize> {
        vec![0]
    }

    /// Get the link value for displaing a link to the admin item.
    /// Returns the value of the id column by default.
    fn get_link_value<'a>(&self, row: &'a Value) -> &'a str {
        row.get(self.get_id_column_name())
            .unwrap()
            .as_str()
            .unwrap()
    }

    /// Get the routes for this admin module.
    /// Extend/modify in implementing structs if needed
    fn get_routes(&self) -> Router<AppState> {
        Router::new()
            .route("/", get(admin_list))
            .route("/{item_id}", get(admin_item_edit).post(admin_item_post))
            .route("/new", get(admin_item_new).post(admin_item_post))
    }

    /// Get the list of items to display for this module
    ///
    /// Should return a vector of rows, where each row is a json object mapping column names to
    /// Json [Value].
    async fn get_list(&self, state: &AppState, request: &Request)
        -> Result<Vec<Value>, AdminError>;

    /// Create a new empty form instance for this module
    /// Returns None if this module doesn't support forms
    fn create_form(&self) -> Option<Box<dyn LahakForm>> {
        None
    }

    /// Populate a form with data from an existing record
    /// Default implementation just returns an empty form
    async fn populate_form(
        &self,
        _state: &AppState,
        _id: &str,
    ) -> Result<Option<Box<dyn LahakForm>>, AdminError> {
        Ok(self.create_form())
    }

    /// Process raw form data into a form instance
    /// Override this to handle your specific form deserialization
    async fn process_form_data(
        &self,
        _form_data: HashMap<String, String>,
    ) -> Result<Option<Box<dyn LahakForm>>, AdminError> {
        Ok(self.create_form())
    }

    /// Handle form submission (create/update)
    async fn handle_form_submission(
        &self,
        _state: &AppState,
        _id: Option<&str>,
        _form: Box<dyn LahakForm>,
    ) -> Result<(), AdminError> {
        Ok(())
    }
}
