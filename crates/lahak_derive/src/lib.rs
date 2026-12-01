#![warn(missing_docs)]

//! Procedural macros used by the Lahak framework.
//!
//! The macros in this crate back [`lahak::run!`](https://docs.rs/lahak) and
//! derive form, CSRF, template response, and row conversion implementations.
//! Applications normally import them from the `lahak` umbrella crate.

use proc_macro::TokenStream;

mod crate_path;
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
/// The derive generates one `lahak_core::forms::BoundField` per rendered field,
/// manages the form error map, and integrates with `validator`.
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
/// Both reserved fields are excluded from generated fields automatically, so
/// they do not need `#[widget(skip)]`.
///
/// Use container attributes to rename either field:
///
/// ```ignore
/// #[derive(LahakForm, Default, Validate)]
/// #[lahak_form(errors = "form_errors")]
/// #[csrf(field = "token")]
/// struct LoginForm {
///     #[widget(TextInput::new(), label = "Username")]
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
/// use lahak_core::forms::{FormErrors, PasswordInput, TextInput, Textarea};
/// use lahak_derive::LahakForm;
/// use validator::Validate;
///
/// #[derive(LahakForm, Default, Validate)]
/// struct LoginForm {
///     #[widget(TextInput::new().attr("autocomplete", "username"), label = "Username")]
///     #[validate(length(min = 3))]
///     username: String,
///
///     #[widget(PasswordInput::new(), label = "Password")]
///     #[validate(length(min = 8, max = 1024))]
///     password: String,
///
///     #[widget(Textarea::new().rows(4))]
///     bio: String,
///
///     #[serde(skip)]
///     pub _form_errors: Option<FormErrors>,
/// }
/// ```
///
/// # Widget attributes
///
/// The first positional argument is an expression implementing
/// `lahak_core::forms::Widget`. Named options configure the bound field:
///
/// - `#[widget]` - Include the field with a type-inferred widget.
/// - `#[widget(TextInput::new())]` - Use an explicit widget.
/// - `#[widget(PasswordInput::new(), label = "password")]` - Set a label key.
/// - `#[widget(help_text = "help-key")]` - Render help text below the control.
/// - `#[widget(required = true)]` - Override required-state inference.
/// - `#[widget(disabled = true)]`, `#[widget(readonly = true)]`.
/// - `#[widget(skip)]` - Skip the field entirely.
/// - `#[widget(options = "field_name")]` - Use another field as the choice
///   source. The source field is skipped automatically and may implement
///   `lahak_core::forms::ChoicesSource` (`Choices` or
///   `Vec<(String, String)>`).
/// - `#[widget(selected = "field_name")]` - Override the field providing
///   selected values for a multiple-choice widget. Defaults to the annotated
///   field.
///
/// # Widget inference
///
/// Without an explicit widget expression, the derive chooses:
///
/// - `bool` → `CheckboxInput`
/// - integer and float types → `NumberInput`
/// - scalar with `options` → `Select`
/// - `Vec<T>` with `options` → `SelectMultiple`
/// - everything else → `TextInput`
///
/// `Option<T>` fields are not required and infer the widget for `T`; `bool`
/// checkboxes are also optional by default. `Vec<T>` without `options` or an
/// explicit widget is a compile error.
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

/// Implements [`IntoResponse`](https://docs.rs/axum/latest/axum/response/trait.IntoResponse.html)
/// for [`askama::Template`](https://docs.rs/askama/latest/askama/trait.Template.html).
/// Enables returning a template from an Axum route.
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
