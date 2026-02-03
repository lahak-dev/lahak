use axum::extract::Request;
use axum::routing::get;
use axum::Router;
use serde_json::Value;

use crate::core::{forms::LahakForm, state::AppState};

use super::errors::AdminError;
use super::routes::{admin_item_edit, admin_item_new, admin_item_post, admin_list};

pub enum FormSource<'form_origin> {
    Empty,
    FromRequest(&'form_origin [u8]),
    FromInstance {
        id: &'form_origin str,
        state: &'form_origin AppState,
    },
}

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
    fn get_list_columns(&self) -> &'static [&'static str];

    /// Index of the columns displaying link to the item
    fn get_link_column_indexes(&self) -> &'static [usize] {
        &[0]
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

    /// Create a form instance for this module from the specified source.
    ///
    /// # Parameters
    /// - `source`: The source from which to create the form:
    ///   - `FormSource::Empty` - Create a new empty form with default values
    ///   - `FormSource::FromRequest` - Create a form from submitted form data (for validation/processing)
    ///   - `FormSource::FromInstance` - Create a form populated with data from an existing database record
    ///
    /// # Returns
    /// - `Ok(Some(form))` - A boxed form instance if this module supports forms
    /// - `Ok(None)` - If this module doesn't support forms or the source type is not handled
    /// - `Err(AdminError)` - If an error occurred while creating the form
    async fn get_form(
        &self,
        _source: FormSource<'_>,
    ) -> Result<Option<Box<dyn LahakForm>>, AdminError> {
        Ok(None)
    }

    /// Optionally use a different form for adding an entry. By default uses the same
    /// form as editing [AdminModule::get_form].
    async fn get_add_form(
        &self,
        source: FormSource<'_>,
    ) -> Result<Option<Box<dyn LahakForm>>, AdminError> {
        self.get_form(source).await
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
