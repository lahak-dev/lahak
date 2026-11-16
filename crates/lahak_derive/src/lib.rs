use proc_macro::TokenStream;

mod csrf_protected;
mod form_attrs;
mod from_row;
mod lahak_form;
mod template_response;

/// Derive macro implementing `From<tokio_postgres::Row>` for a struct.
/// The struct must have named fields.
///
/// This macro generates an implementation of the `From<tokio_postgres::Row>` trait
/// for the annotated struct.
///
/// It extracts values from the PostgreSQL row by field name
/// and initializes the struct fields accordingly.
///
/// ```ignore
/// use tokio_postgres::Row;
///
/// #[derive(FromRow)]
/// struct Member {
///     id: i32,
///     name: String,
///     age: i32,
/// }
///
/// // Assume `row` is a tokio_postgres::Row retrieved from a PostgreSQL database
/// let row: Row = /* Retrieve row from database */;
///
/// let member: Member = row.into();
/// ```
#[proc_macro_derive(FromRow, attributes(from_row))]
pub fn from_row_derive(input: TokenStream) -> TokenStream {
    from_row::from_row_impl(input)
}

/// Derive macro for implementing the `LahakForm` trait.
///
/// This macro generates form functionality for structs, including widget
/// generation, error handling, and validation integration.
///
/// # Reserved fields
///
/// The form must have an errors field named `_form_errors` by default:
///
/// ```ignore
/// #[serde(skip)]
/// pub _form_errors: Option<lahak_core::forms::FormErrors>,
/// ```
///
/// The CSRF token field is named `authentication_token` by default and is
/// optional for forms that are not submitted through `CsrfProtectedForm`.
///
/// Both reserved fields are excluded from widget generation automatically, so
/// they do not need `#[widget(skip)]`.
///
/// Use container attributes to rename either field:
///
/// ```ignore
/// #[derive(LahakForm, Default, Validate)]
/// #[lahak_form(errors = "form_errors")]
/// #[csrf(field = "token")]
/// struct LoginForm {
///     #[widget(label = "Username")]
///     #[validate(length(min = 3))]
///     username: String,
///
///     pub token: String,
///
///     #[serde(skip)]
///     pub form_errors: Option<lahak_core::forms::FormErrors>,
/// }
/// ```
///
/// # Example
///
/// ```ignore
/// use lahak_derive::LahakForm;
/// use lahak_core::forms::FormErrors;
/// use validator::Validate;
///
/// #[derive(LahakForm, Default, Validate)]
/// struct LoginForm {
///     #[widget(label = "Username")]
///     #[validate(length(min = 3))]
///     username: String,
///
///     #[widget(input_type = "password", label = "Password")]
///     #[validate(length(min = 4))]
///     password: String,
///
///     #[serde(skip)]
///     pub _form_errors: Option<FormErrors>,
/// }
/// ```
///
/// # Widget Attributes
///
/// - `#[widget]` - Include field as form widget (default: text input)
/// - `#[widget(input_type = "password")]` - Set input type
/// - `#[widget(label = "Custom Label")]` - Set custom label
/// - `#[widget(required = true)]` - Mark field as required
/// - `#[widget(skip)]` - Skip field in form generation
/// - `#[widget(options = "field_name")]` - Populate choices for a multiple-choice
///   widget from another field. The referenced field is skipped automatically
///   and may be a `Vec<(String, String)>` or `WidgetChoices`
/// - `#[widget(selected = "field_name")]` - Override the field providing selected
///   values for a multiple-choice widget (defaults to the widget's own field)
#[proc_macro_derive(LahakForm, attributes(widget, lahak_form, csrf))]
pub fn lahak_form_derive(input: TokenStream) -> TokenStream {
    lahak_form::lahak_form_impl(input)
}

/// Derive macro implementing the `CsrfProtected` trait.
///
/// The macro reads a field named `authentication_token` by default. Use
/// `#[csrf(field = "field_name")]` to read a differently named field:
///
/// ```ignore
/// use lahak_derive::CsrfProtected;
///
/// #[derive(CsrfProtected)]
/// #[csrf(field = "token")]
/// struct UpdateForm {
///     token: String,
/// }
/// ```
#[proc_macro_derive(CsrfProtected, attributes(csrf))]
pub fn csrf_protected_derive(input: TokenStream) -> TokenStream {
    csrf_protected::csrf_protected_impl(input)
}

/// Implements [IntoResponse] for [askama::Template]. Enables returning a template from am axum
/// route.
///
/// In case of rendering error it'll return a 500 Internal Server Error response.
///
/// # Example
///
/// ```ignore
/// use askama::Template;
/// use axum::response::IntoResponse;
/// use lahak_derive::TemplateResponse;
///
/// #[derive(Template, TemplateResponse)]
/// #[template(path = "hello.html")]
/// struct HelloTemplate {
///     body: String,
/// }
///
/// async fn index() -> impl IntoResponse {
///     HelloTemplate {
///         body: "Hello, world!".to_string(),
///     }
/// }
/// ```
#[proc_macro_derive(TemplateResponse)]
pub fn template_response(input: TokenStream) -> TokenStream {
    template_response::template_response_impl(input)
}
