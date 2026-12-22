use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields};

pub(crate) fn template_response_impl(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    // Extract the name of the struct
    let struct_name = &input.ident;
    let has_meta = matches!(
        &input.data,
        Data::Struct(data)
            if matches!(
                &data.fields,
                Fields::Named(fields)
                    if fields.named.iter().any(|field| {
                        field.ident.as_ref().is_some_and(|ident| ident == "meta")
                    })
            )
    );

    let render = if has_meta {
        quote! {{
            let values = [("meta", &self.meta as &dyn std::any::Any)];
            self.render_with_values(&values)
        }}
    } else {
        quote! { self.render() }
    };

    let core_path = crate::crate_path::lahak_core();
    let axum = quote! { #core_path::axum };

    let expanded = quote! {
        impl #axum::response::IntoResponse for #struct_name {
            fn into_response(self) -> #axum::response::Response {
                match #render {
                    Ok(body) => {
                        let headers = [(#axum::http::header::CONTENT_TYPE, "text/html")];
                        #axum::response::IntoResponse::into_response((headers, body))
                    },
                    Err(e) => {
                        #axum::response::IntoResponse::into_response((
                            #axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            format!("Template rendering error: {}", e),
                        ))
                    }
                }
            }
        }
    };

    TokenStream::from(expanded)
}
