use darling::FromField;
use proc_macro::TokenStream;
use quote::quote;
use syn::{self, parse_macro_input, Data, DeriveInput, Field, Fields};

#[derive(Debug, FromField)]
#[darling(attributes(widget))]
struct WidgetAttr {
    input_type: Option<String>,
    label: Option<String>,
    skip: Option<bool>,
}

pub fn lahak_form_impl(input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as DeriveInput);

    // Extract the name of the struct
    let struct_name = &input.ident;

    // This works only for structs
    if let Data::Struct(ref data) = input.data {
        // And the struct must have named fields
        if let Fields::Named(ref fields) = data.fields {
            // let field_names = fields.named.iter().map(|f| &f.ident);
            // let field_types = fields.named.iter().map(|f| &f.ty);
            // let field_attrs = fields.named.iter().map(|f| &f.attrs);
            let widgets: Vec<_> = fields
                .named
                .iter()
                .filter_map(|f| {
                    let ident = f.ident.as_ref().unwrap();
                    let field_name = ident.to_string();
                    let attrs = WidgetAttr::from_field(f).unwrap();
                    let label = attrs.label.clone().unwrap_or_else(|| field_name.clone());
                    let input_type = attrs.input_type.unwrap_or_else(|| "text".to_string());
                    let skip = attrs.skip.unwrap_or(false);

                    if skip {
                        return None;
                    }

                    Some(quote! {
                        crate::core::widgets::Widget {
                            id: format!("id_{}", #field_name),
                            name: #field_name.to_string(),
                            input_type: #input_type.into(),
                            label: #label.into(),
                            value: self.#ident.clone(),
                            ..crate::core::widgets::Widget::default()
                        },
                    })
                })
                .collect();

            let expanded = quote! {

                impl crate::core::forms::LahakForm for #struct_name {
                    fn get_widgets(&self) -> Vec<crate::core::widgets::Widget> {
                            // dummy widget for global form errors
                            vec![
                                crate::core::widgets::Widget {
                                    input_type: crate::core::widgets::InputType::Global,
                                    ..crate::core::widgets::Widget::default()
                                },
                                #(#widgets)*
                            ]
                    }
                }
            };

            // Return the generated implementation
            TokenStream::from(expanded)
        } else {
            quote! {
                compile_error!("LahakForm macro only supports structs with named fields");
            }
            .into()
        }
    } else {
        quote! {
            compile_error!("LahakForm macro only supports struct input");
        }
        .into()
    }
}

pub fn add_lahak_form_errors_impl(_args: TokenStream, input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as DeriveInput);

    // Get the name of the struct
    // let name = input.ident;

    // Generate the new field
    let new_field: Field = syn::parse_quote! {
        pub errors: Vec<String>,
    };

    // Generate the modified struct
    let expanded = match input.clone().data {
        Data::Struct(mut data_struct) => {
            match &mut data_struct.fields {
                Fields::Named(fields_named) => {
                    fields_named.named.push(new_field);
                }
                Fields::Unnamed(fields_unnamed) => {
                    fields_unnamed.unnamed.push(new_field);
                }
                Fields::Unit => {
                    // Handle unit structs if necessary
                }
            }

            quote! {
                #input
            }
        }
        _ => quote! {
            compile_error!("AddField can only be used with structs");
        },
    };

    // Return the generated impl
    TokenStream::from(expanded)
}
