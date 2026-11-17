//! Resolve the path to `lahak-core` from the consuming crate.
//!
//! Applications may depend on `lahak-core` directly or on the `lahak` umbrella
//! crate, which re-exports it as `lahak::core`.

use proc_macro2::{Span, TokenStream};
use proc_macro_crate::{crate_name, FoundCrate};
use quote::quote;
use syn::Ident;

/// Return a path that refers to `lahak-core` in the consuming crate.
pub fn lahak_core() -> TokenStream {
    if let Ok(found) = crate_name("lahak-core") {
        return match found {
            FoundCrate::Itself => quote!(crate),
            FoundCrate::Name(name) => {
                let ident = Ident::new(&name.replace('-', "_"), Span::call_site());
                quote!(::#ident)
            }
        };
    }

    match crate_name("lahak") {
        Ok(FoundCrate::Itself) => quote!(crate::core),
        Ok(FoundCrate::Name(name)) => {
            let ident = Ident::new(&name.replace('-', "_"), Span::call_site());
            quote!(::#ident::core)
        }
        Err(_) => quote!(lahak_core),
    }
}
