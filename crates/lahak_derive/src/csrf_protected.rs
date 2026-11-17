use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields};

use crate::form_attrs::csrf_field;

pub fn csrf_protected_impl(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let struct_name = &input.ident;

    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => fields,
            _ => {
                return quote! {
                    compile_error!("CsrfProtected can only be derived for structs with named fields");
                }
                .into();
            }
        },
        _ => {
            return quote! {
                compile_error!("CsrfProtected can only be derived for structs");
            }
            .into();
        }
    };

    let token_field = match csrf_field(&input.attrs) {
        Ok(field) => field,
        Err(error) => return error.to_compile_error().into(),
    };

    if !fields
        .named
        .iter()
        .any(|field| field.ident.as_ref() == Some(&token_field))
    {
        return syn::Error::new_spanned(
            struct_name,
            format!(
                "`CsrfProtected` requires a field named `{token_field}`.\n\n\
                 Add it to the struct, or choose the existing token field with:\n\n\
                     #[csrf(field = \"field_name\")]"
            ),
        )
        .to_compile_error()
        .into();
    }

    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let core_path = crate::crate_path::lahak_core();

    quote! {
        impl #impl_generics #core_path::forms::CsrfProtected for #struct_name #ty_generics #where_clause {
            fn authentication_token(&self) -> &str {
                &self.#token_field
            }
        }
    }
    .into()
}
