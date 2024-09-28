use darling::FromField;
use proc_macro::TokenStream;
use quote::quote;
use syn::{self, parse_macro_input, Data, DeriveInput, Field, Fields, FieldsNamed, ItemStruct};

#[derive(Debug, FromField)]
#[darling(attributes(widget))]
struct WidgetAttr {
    input_type: Option<String>,
    label: Option<String>,
    skip: Option<bool>,
    required: Option<bool>,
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
            let widgets = map_fields_to_widgets(fields);
            let errors_fields = get_error_fields(fields);

            let expanded = quote! {

                impl crate::core::forms::LahakForm for #struct_name {
                    fn get_widgets(&self) -> Vec<crate::core::widgets::Widget> {
                            // dummy widget for global form errors
                            vec![
                                crate::core::widgets::Widget {
                                    input_type: crate::core::widgets::InputType::Global,
                                    name: "__global__".to_string(),
                                    errors: self.errors.get("__global__"),
                                    ..crate::core::widgets::Widget::default()
                                },
                                #(#widgets)*
                            ]
                    }
                    fn add_error_to_field(&mut self, field: &str, error: &validator::ValidationError) -> Result<(), String> {
                        if self.errors.is_empty() {
                            #(self.errors.insert(#errors_fields.to_string(), vec![]);)*
                        }

                        if !self.errors.contains_key(field) {
                            return Err(format!("Field {} not found", field));
                        }

                        let converted_error = crate::core::forms::convert_error_to_fluent(error);
                        self.errors.get_mut(field).unwrap().push(converted_error);
                        Ok(())
                    }

                    fn get_errors(&self) -> &crate::core::forms::FormErrors {
                        &self.errors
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

/// helper function to map struct fields to widgets
fn map_fields_to_widgets(fields: &FieldsNamed) -> Vec<proc_macro2::TokenStream> {
    fields
        .named
        .iter()
        .filter_map(|f| {
            let ident = f.ident.as_ref().unwrap();
            let field_name = ident.to_string();
            let attrs = WidgetAttr::from_field(f).unwrap();
            let label = attrs.label.clone().unwrap_or_else(|| field_name.clone());
            let input_type = attrs.input_type.unwrap_or_else(|| "text".to_string());
            let required = attrs.required.unwrap_or_default();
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
                    required: #required,
                    value: self.#ident.clone().to_string(),
                    errors: self.errors.get(#field_name),
                    ..crate::core::widgets::Widget::default()
                },
            })
        })
        .collect()
}

/// a helper function to get the error fields, adding the __global__ field for global form errors
fn get_error_fields(fields: &FieldsNamed) -> Vec<String> {
    let mut field_names: Vec<String> = fields
        .named
        .iter()
        .filter_map(|f| {
            let ident = f.ident.as_ref().unwrap();
            let field_name = ident.to_string();
            let attrs = WidgetAttr::from_field(f).unwrap();
            let skip = attrs.skip.unwrap_or(false);
            if skip {
                return None;
            }
            Some(field_name)
        })
        .collect();

    field_names.push("__global__".to_string());

    field_names
}

pub fn add_lahak_form_errors_impl(_args: TokenStream, input: TokenStream) -> TokenStream {
    // Parse the input tokens into a syntax tree
    let input = parse_macro_input!(input as ItemStruct);

    // Get the name of the struct
    let name = input.ident;

    // Generate the new field
    let new_field: Field = syn::parse_quote! {
        #[widget(skip)]
        #[serde(skip)]
        pub errors: crate::core::forms::FormErrors
    };

    // Generate the modified struct
    let expanded = {
        let vis = input.vis;
        let attrs = input.attrs;
        let fields = match input.fields {
            Fields::Named(mut fields_named) => {
                fields_named.named.push(new_field);
                Fields::Named(fields_named)
            }
            Fields::Unnamed(mut fields_unnamed) => {
                fields_unnamed.unnamed.push(new_field);
                Fields::Unnamed(fields_unnamed)
            }
            Fields::Unit => Fields::Unit,
        };

        quote! {
            #(#attrs)*
            #vis struct #name #fields
        }
    };

    // Return the generated impl
    TokenStream::from(expanded)
}
