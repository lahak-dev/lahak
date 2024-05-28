use proc_macro::TokenStream;
use quote::quote;
use syn::{self, parse_macro_input, Data, DeriveInput, Fields};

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
#[proc_macro_derive(FromRow)]
pub fn from_row(input: TokenStream) -> TokenStream {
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
