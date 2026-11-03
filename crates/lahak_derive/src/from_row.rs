use darling::FromField;
use proc_macro::TokenStream;
use quote::quote;
use syn::{self, parse_macro_input, Data, DeriveInput, Fields};

#[derive(Debug, FromField)]
#[darling(attributes(from_row))]
struct FromRowAttr {
    skip: Option<bool>,
}

pub fn from_row_impl(input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as DeriveInput);

    // Extract the name of the struct
    let struct_name = &input.ident;

    let fields = if let Data::Struct(data) = &input.data {
        if let Fields::Named(fields) = &data.fields {
            fields.named.iter().collect::<Vec<_>>()
        } else {
            return quote! {
                compile_error!("FromRow can only be derived for structs with named fields");
            }
            .into();
        }
    } else {
        return quote! {
            compile_error!("FromRow can only be derived for structs");
        }
        .into();
    };

    let field_getters = fields.iter().map(|f| {
        let attrs = FromRowAttr::from_field(f).unwrap();
        let name = &f.ident;
        if attrs.skip.unwrap_or(false) {
            quote! { #name: Default::default() }
        } else {
            quote! { #name: row.get(stringify!(#name)) }
        }
    });

    let expanded = quote! {
        impl From<tokio_postgres::Row> for #struct_name {
            fn from(row: tokio_postgres::Row) -> Self {
                Self {
                    #(#field_getters),*
                }
            }
        }
    };
    TokenStream::from(expanded)
}
