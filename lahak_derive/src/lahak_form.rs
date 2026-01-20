use darling::FromField;
use heck::ToKebabCase;
use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, DeriveInput, Fields, FieldsNamed};

#[derive(Debug, FromField)]
#[darling(attributes(widget))]
struct WidgetAttr {
    input_type: Option<String>,
    label: Option<String>,
    skip: Option<bool>,
    required: Option<bool>,
}

pub fn lahak_form_impl(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let struct_name = &input.ident;

    let fields = match &input.data {
        syn::Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => fields,
            _ => {
                return quote! {
                    compile_error!("LahakForm can only be derived for structs with named fields");
                }
                .into();
            }
        },
        _ => {
            return quote! {
                compile_error!("LahakForm can only be derived for structs");
            }
            .into();
        }
    };

    // Check that errors field exists and has correct type
    let errors_field = fields
        .named
        .iter()
        .find(|f| f.ident.as_ref().is_some_and(|ident| ident == "errors"));

    if errors_field.is_none() {
        return quote! {
            compile_error!(
                "Missing required 'errors' field for LahakForm.\n\n\
                 Add this line to your struct:\n\n\
                     #[widget(skip)]\n\
                     #[serde(skip)]\n\
                     pub errors: Option<crate::core::forms::FormErrors>,\n\n\
                 Don't forget to add FormErrors to your imports:\n\n\
                     use crate::core::forms::FormErrors;\n\n\
                 Full example:\n\
                     #[derive(LahakForm, Default)]\n\
                     struct MyForm {\n\
                         #[widget]\n\
                         username: String,\n\
                         #[widget(skip)]\n\
                         #[serde(skip)]\n\
                         pub errors: Option<crate::core::forms::FormErrors>,\n\
                     }"
            );
        }
        .into();
    }

    let widgets = map_fields_to_widgets(fields);
    let field_setters = generate_field_setters(fields);

    let expanded = quote! {
        impl crate::core::forms::LahakForm for #struct_name {
            fn get_widgets(&self) -> Vec<crate::core::widgets::Widget<'_>> {
                vec![
                    crate::core::widgets::Widget {
                        input_type: crate::core::widgets::InputType::Global,
                        name: "__global__".to_string(),
                        errors: self.errors.as_ref().and_then(|e| e.get("__global__")),
                        ..crate::core::widgets::Widget::default()
                    },
                    #(#widgets)*
                ]
            }

            fn add_error_to_field(&mut self, field: &str, error: &validator::ValidationError) -> Result<(), String> {
                // Initialize errors HashMap if it doesn't exist
                if self.errors.is_none() {
                    self.errors = Some(std::collections::HashMap::new());
                }

                let errors = self.errors.as_mut().unwrap();

                // Add empty vec for field if it doesn't exist
                if !errors.contains_key(field) {
                    errors.insert(field.to_string(), vec![]);
                }

                let converted_error = crate::core::forms::convert_error_to_fluent(error);
                errors.get_mut(field).unwrap().push(converted_error);
                Ok(())
            }

            fn get_errors(&self) -> Option<&crate::core::forms::FormErrors> {
                self.errors.as_ref()
            }

            fn from_form_data(data: &str) -> Result<Self, Box<dyn std::error::Error>>
            where
                Self: Sized,
            {
                Self::from_form_bytes(data.as_bytes())
            }

            fn from_form_bytes(data: &[u8]) -> Result<Self, Box<dyn std::error::Error>>
            where
                Self: Sized,
            {
                use std::str::FromStr;

                // Parse the URL-encoded data into a HashMap
                let parsed: std::collections::HashMap<String, String> =
                    serde_urlencoded::from_bytes(data)?;

                // Create a new instance with default values
                let mut instance = Self::default();

                // Set each field from the parsed data
                #(#field_setters)*

                Ok(instance)
            }
        }
    };

    TokenStream::from(expanded)
}

/// Helper function to map struct fields to widgets
fn map_fields_to_widgets(fields: &FieldsNamed) -> Vec<proc_macro2::TokenStream> {
    fields
        .named
        .iter()
        .filter_map(|f| {
            let ident = f.ident.as_ref().unwrap();
            let field_name = ident.to_string();

            // Skip the errors field - it's not a form input
            if field_name == "errors" {
                return None;
            }

            let attrs = WidgetAttr::from_field(f).unwrap_or(WidgetAttr {
                input_type: None,
                label: None,
                skip: Some(false),
                required: None,
            });

            let label = attrs
                .label
                .clone()
                .unwrap_or_else(|| field_name.to_kebab_case());

            // Determine input type based on field type if not explicitly set
            let input_type = attrs.input_type.unwrap_or_else(|| {
                // Check if field type is bool
                if let syn::Type::Path(type_path) = &f.ty {
                    if let Some(segment) = type_path.path.segments.last() {
                        if segment.ident == "bool" {
                            return "checkbox".to_string();
                        }
                    }
                }
                "text".to_string()
            });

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
                    errors: self.errors.as_ref().and_then(|e| e.get(#field_name)),
                    ..crate::core::widgets::Widget::default()
                },
            })
        })
        .collect()
}

/// Helper function to generate field setters for form deserialization
fn generate_field_setters(fields: &FieldsNamed) -> Vec<proc_macro2::TokenStream> {
    fields
        .named
        .iter()
        .filter_map(|f| {
            let ident = f.ident.as_ref().unwrap();
            let field_name = ident.to_string();
            let ty = &f.ty;

            let attrs = WidgetAttr::from_field(f).unwrap_or(WidgetAttr {
                input_type: None,
                label: None,
                skip: Some(false),
                required: None,
            });

            let skip = attrs.skip.unwrap_or(false);
            if skip {
                return None;
            }

            // Generate code to parse and set the field
            // Handle special types differently
            let parse_logic = if is_bool_type(ty) {
                // For bool fields, presence means true (checkbox behavior)
                quote! {
                    if let Some(value) = parsed.get(#field_name) {
                        instance.#ident = value == "on" || value == "true" || value == "1";
                    }
                }
            } else if is_option_type(ty) {
                // For Option types, use FromStr on the inner type
                quote! {
                    if let Some(value) = parsed.get(#field_name) {
                        if !value.is_empty() {
                            instance.#ident = Some(value.parse()?);
                        }
                    }
                }
            } else {
                // For other types, use FromStr
                quote! {
                    if let Some(value) = parsed.get(#field_name) {
                        instance.#ident = value.parse().map_err(|e| {
                            format!("Failed to parse field '{}': {}", #field_name, e)
                        })?;
                    }
                }
            };

            Some(parse_logic)
        })
        .collect()
}

/// Check if a type is bool
fn is_bool_type(ty: &syn::Type) -> bool {
    if let syn::Type::Path(type_path) = ty {
        if let Some(segment) = type_path.path.segments.last() {
            return segment.ident == "bool";
        }
    }
    false
}

/// Check if a type is Option<T>
fn is_option_type(ty: &syn::Type) -> bool {
    if let syn::Type::Path(type_path) = ty {
        if let Some(segment) = type_path.path.segments.last() {
            return segment.ident == "Option";
        }
    }
    false
}
