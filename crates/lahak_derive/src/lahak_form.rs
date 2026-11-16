use std::collections::HashSet;

use darling::FromField;
use heck::ToKebabCase;
use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, DeriveInput, Field, Fields};

use crate::form_attrs::form_fields;

#[derive(Debug, FromField)]
#[darling(attributes(widget))]
struct WidgetAttr {
    input_type: Option<String>,
    label: Option<String>,
    skip: Option<bool>,
    required: Option<bool>,
    /// Name of the field holding the `(value, label)` choices for a
    /// multiple-choice widget.
    options: Option<String>,
    /// Name of the field holding the selected values. Defaults to the field
    /// the attribute is declared on.
    selected: Option<String>,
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

    let (errors_field, csrf_field) = match form_fields(&input.attrs) {
        Ok(fields) => fields,
        Err(error) => return error.to_compile_error().into(),
    };

    // Check that the errors field exists.
    if !fields
        .named
        .iter()
        .any(|field| field.ident.as_ref() == Some(&errors_field))
    {
        return syn::Error::new_spanned(
            struct_name,
            format!(
                "Missing required `{errors_field}` field for LahakForm.\n\n\
                 Add this line to your struct:\n\n\
                     #[serde(skip)]\n\
                     pub {errors_field}: Option<lahak_core::forms::FormErrors>,\n\n\
                 Don't forget to add FormErrors to your imports:\n\n\
                     use lahak_core::forms::FormErrors;\n\n\
                 If your form uses a different field name, configure it with:\n\n\
                     #[lahak_form(errors = \"field_name\")]\n\n\
                 Full example:\n\
                     #[derive(LahakForm, Default)]\n\
                     struct MyForm {{\n\
                         #[widget]\n\
                         username: String,\n\
                         #[serde(skip)]\n\
                         pub {errors_field}: Option<lahak_core::forms::FormErrors>,\n\
                     }}"
            ),
        )
        .to_compile_error()
        .into();
    }

    // Parse each field's attributes once so the choices sources can be
    // discovered before deciding which fields become widgets.
    let fields_and_attrs: Vec<(&Field, WidgetAttr)> = fields
        .named
        .iter()
        .map(|f| {
            (
                f,
                WidgetAttr::from_field(f).unwrap_or(WidgetAttr {
                    input_type: None,
                    label: None,
                    skip: Some(false),
                    required: None,
                    options: None,
                    selected: None,
                }),
            )
        })
        .collect();

    // A field named by `options` only supplies choices; it is never rendered
    // as a widget itself.
    let option_sources: HashSet<String> = fields_and_attrs
        .iter()
        .filter_map(|(_, attrs)| attrs.options.as_deref())
        .map(|name| parse_field_name(name).to_string())
        .collect();

    let fields_and_attrs_without_skipped: Vec<(&Field, WidgetAttr)> = fields_and_attrs
        .into_iter()
        .filter(|(f, attrs)| {
            let ident = f.ident.as_ref().expect("named field");

            // Reserved fields are internal to form handling and are never
            // rendered as widgets.
            if ident == &errors_field || ident == &csrf_field {
                return false;
            }

            if option_sources.contains(&ident.to_string()) {
                return false;
            }

            !attrs.skip.unwrap_or(false)
        })
        .collect();

    let widgets = map_fields_to_widgets(&fields_and_attrs_without_skipped, &errors_field);

    let expanded = quote! {
        impl lahak_core::forms::LahakForm for #struct_name {
            fn get_widgets(&self) -> Vec<lahak_core::widgets::Widget<'_>> {
                vec![
                    lahak_core::widgets::Widget {
                        input_type: lahak_core::widgets::InputType::Global,
                        name: "__global__".to_string(),
                        errors: self.#errors_field.as_ref().and_then(|e| e.get("__global__")),
                        ..lahak_core::widgets::Widget::default()
                    },
                    #(#widgets)*
                ]
            }

            fn add_error_to_field(&mut self, field: &str, error: &validator::ValidationError) -> Result<(), String> {
                // Initialize errors HashMap if it doesn't exist
                if self.#errors_field.is_none() {
                    self.#errors_field = Some(std::collections::HashMap::new());
                }

                let errors = self.#errors_field.as_mut().unwrap();

                // Add empty vec for field if it doesn't exist
                if !errors.contains_key(field) {
                    errors.insert(field.to_string(), vec![]);
                }

                let converted_error = lahak_core::forms::convert_error_to_fluent(error);
                errors.get_mut(field).unwrap().push(converted_error);
                Ok(())
            }

            fn get_errors(&self) -> Option<&lahak_core::forms::FormErrors> {
                self.#errors_field.as_ref()
            }

        }
    };

    TokenStream::from(expanded)
}

/// Helper function to map struct fields to widgets, should get fields and their attr without skipped
fn map_fields_to_widgets(
    fields_and_attrs: &[(&Field, WidgetAttr)],
    errors_field: &syn::Ident,
) -> Vec<proc_macro2::TokenStream> {
    fields_and_attrs
        .iter()
        .map(|(f, attrs)| {
            let ident = f.ident.as_ref().unwrap();
            let field_name = ident.to_string();

            let label = attrs
                .label
                .clone()
                .unwrap_or_else(|| field_name.to_kebab_case());

            // Determine input type based on field type if not explicitly set
            let input_type = attrs.input_type.as_deref().unwrap_or_else(|| {
                // Check if field type is bool
                if let syn::Type::Path(type_path) = &f.ty {
                    if let Some(segment) = type_path.path.segments.last() {
                        if segment.ident == "bool" {
                            return "checkbox";
                        }
                    }
                }
                "text"
            });

            let required = attrs.required.unwrap_or_default();

            // Multiple-choice widgets take their choices from another field and
            // their current selection from this field (unless overridden with
            // `selected`). They have no scalar value.
            let (value, choices) = match &attrs.options {
                Some(options_field) => {
                    let options_ident = parse_field_name(options_field);
                    let selected_ident = match &attrs.selected {
                        Some(selected_field) => parse_field_name(selected_field),
                        None => ident.clone(),
                    };
                    (
                        quote! { String::new() },
                        quote! {
                            options: lahak_core::widgets::WidgetOptionsSource::widget_options(&self.#options_ident),
                            selected_values: self.#selected_ident.clone(),
                        },
                    )
                }
                None => (quote! { self.#ident.clone().to_string() }, quote! {}),
            };

            quote! {
                lahak_core::widgets::Widget {
                    id: format!("id_{}", #field_name),
                    name: #field_name.to_string(),
                    input_type: #input_type.into(),
                    label: #label.into(),
                    required: #required,
                    #choices
                    value: #value,
                    errors: self.#errors_field.as_ref().and_then(|e| e.get(#field_name)),
                    ..lahak_core::widgets::Widget::default()
                },
            }
        })
        .collect()
}

fn parse_field_name(name: &str) -> syn::Ident {
    syn::parse_str::<syn::Ident>(name)
        .unwrap_or_else(|_| panic!("`{name}` is not a valid field name"))
}
