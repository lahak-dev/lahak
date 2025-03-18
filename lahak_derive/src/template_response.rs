use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, DeriveInput};

pub(crate) fn template_response_impl(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    // Extract the name of the struct
    let struct_name = &input.ident;

    let expanded = quote! {
        impl axum::response::IntoResponse for #struct_name {
            fn into_response(self) -> axum::response::Response {
                match self.render() {
                    Ok(body) => {
                        let headers = [(axum::http::header::CONTENT_TYPE, "text/html")];
                        (headers, body).into_response()
                    },
                    Err(e) => {
                        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, format!("Template rendering error: {}", e)).into_response()
                    }
                }
            }
        }
    };

    TokenStream::from(expanded)
}
