use proc_macro::TokenStream;
use quote::quote;
use syn::{self, parse_macro_input, Data, DeriveInput, Fields};

pub fn from_row_impl(input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as DeriveInput);

    // Extract the name of the struct
    let struct_name = &input.ident;

    // This works only for structs
    if let Data::Struct(ref data) = input.data {
        // And the struct must have named fields
        if let Fields::Named(ref fields) = data.fields {
            let field_names = fields.named.iter().map(|f| &f.ident);

            let expanded = quote! {
                impl From<tokio_postgres::Row> for #struct_name {
                    fn from(row: tokio_postgres::Row) -> Self {
                        Self {
                            #(
                                #field_names: row.get(stringify!(#field_names)),
                            )*
                        }
                    }
                }
            };

            // Return the generated implementation
            TokenStream::from(expanded)
        } else {
            panic!("FromRow macro only supports structs with named fields");
        }
    } else {
        panic!("FromRow macro only supports struct input");
    }
}
