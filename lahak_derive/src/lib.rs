use proc_macro::TokenStream;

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

/// Derive macro for generating form-related functionality for a struct.
///
/// This macro is used to derive the `LahakForm` trait for a struct, enabling
/// it to be used as a form in a web application. The struct must have named fields.
///
/// The macro allows customization of form widgets by using the `#[widget]` attribute
/// on the struct fields.
///
/// Don't forget to use `add_lahak_form_errors` to properly handle global form errors.
///
/// Example:
/// ```ignore
///
/// #[add_lahak_form_errors]
/// #[derive(LahakForm)]
/// struct LoginForm {
///     #[widget(type = "text")]
///     username: String,
///
///     #[widget(type = "password")]
///     password: String,
/// }
/// ```
///
/// The generated implementation provides functionality to render the form
/// and handle form submissions.
#[proc_macro_derive(LahakForm, attributes(widget))]
pub fn lahak_form(input: TokenStream) -> TokenStream {
    lahak_form::lahak_form_impl(input)
}

#[proc_macro_attribute]
pub fn add_lahak_form_errors(args: TokenStream, input: TokenStream) -> TokenStream {
    lahak_form::add_lahak_form_errors_impl(args, input)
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
