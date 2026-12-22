use std::collections::{HashMap, HashSet};

use heck::ToKebabCase;
use proc_macro::TokenStream;
use quote::quote;
use syn::{
    parse_macro_input, parse_quote, DeriveInput, Expr, Field, Fields, GenericArgument,
    PathArguments, Type,
};

use crate::form_attrs::{form_fields, widget_attrs, WidgetAttrs};

pub fn lahak_form_impl(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let struct_name = &input.ident;
    let core_path = crate::crate_path::lahak_core();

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
    // discovered before deciding which fields become bound fields.
    let fields_and_attrs: Vec<(&Field, WidgetAttrs)> = match fields
        .named
        .iter()
        .map(|field| widget_attrs(field).map(|attrs| (field, attrs)))
        .collect::<syn::Result<Vec<_>>>()
    {
        Ok(fields) => fields,
        Err(error) => return error.to_compile_error().into(),
    };

    // A field named by `options` only supplies choices; it is never rendered
    // as a field itself.
    let option_sources: HashSet<String> = fields_and_attrs
        .iter()
        .filter_map(|(_, attrs)| attrs.options.as_deref())
        .map(|name| parse_field_name(name).to_string())
        .collect();

    let field_types: HashMap<String, Type> = fields
        .named
        .iter()
        .filter_map(|field| {
            field
                .ident
                .as_ref()
                .map(|ident| (ident.to_string(), field.ty.clone()))
        })
        .collect();

    let fields_and_attrs_without_skipped: Vec<(&Field, WidgetAttrs)> = fields_and_attrs
        .into_iter()
        .filter(|(field, attrs)| {
            let ident = field.ident.as_ref().expect("named field");

            // Reserved fields are internal to form handling and are never
            // rendered as bound fields.
            if ident == &errors_field || ident == &csrf_field {
                return false;
            }

            if option_sources.contains(&ident.to_string()) {
                return false;
            }

            !attrs.skip
        })
        .collect();

    let (bound_fields, choice_validations) = match build_bound_fields(
        &fields_and_attrs_without_skipped,
        &errors_field,
        &field_types,
        &core_path,
    ) {
        Ok(result) => result,
        Err(error) => return error.to_compile_error().into(),
    };

    let expanded = quote! {
        impl #core_path::forms::LahakForm for #struct_name {
            fn fields(&self) -> Vec<#core_path::forms::BoundField<'_>> {
                vec![
                    #(#bound_fields),*
                ]
            }

            fn add_error_to_field(&mut self, field: &str, error: &#core_path::validator::ValidationError) -> Result<(), String> {
                // Initialize errors HashMap if it doesn't exist
                if self.#errors_field.is_none() {
                    self.#errors_field = Some(std::collections::HashMap::new());
                }

                let errors = self.#errors_field.as_mut().unwrap();

                // Add empty vec for field if it doesn't exist
                if !errors.contains_key(field) {
                    errors.insert(field.to_string(), vec![]);
                }

                let converted_error = #core_path::forms::convert_error_to_fluent(error);
                errors.get_mut(field).unwrap().push(converted_error);
                Ok(())
            }

            fn errors(&self) -> Option<&#core_path::forms::FormErrors> {
                self.#errors_field.as_ref()
            }

            fn validate_choices(&self) -> Vec<(&'static str, #core_path::validator::ValidationError)> {
                let mut errors = Vec::new();
                #(#choice_validations)*
                errors
            }
        }
    };

    TokenStream::from(expanded)
}

/// Build one `BoundField` expression per rendered field plus choice validation
/// blocks for fields that declare an `options` source.
fn build_bound_fields(
    fields_and_attrs: &[(&Field, WidgetAttrs)],
    errors_field: &syn::Ident,
    field_types: &HashMap<String, Type>,
    core_path: &proc_macro2::TokenStream,
) -> syn::Result<(Vec<proc_macro2::TokenStream>, Vec<proc_macro2::TokenStream>)> {
    let mut bound_fields = Vec::new();
    let mut choice_validations = Vec::new();

    for (field, attrs) in fields_and_attrs {
        let ident = field.ident.as_ref().expect("named field");
        let field_name = ident.to_string();

        let label = attrs
            .label
            .clone()
            .unwrap_or_else(|| field_name.to_kebab_case());

        let widget_expr = match attrs.widget.clone() {
            Some(widget) => widget,
            None => default_widget_expr(&field.ty, attrs.options.is_some(), core_path)?,
        };

        // Checkboxes are optional unless explicitly required: a `required`
        // checkbox must be checked before the form can be submitted, which is
        // rarely what a boolean flag means.
        let required = attrs
            .required
            .unwrap_or_else(|| !is_option_type(&field.ty) && !is_bool_type(&field.ty));
        let disabled = attrs.disabled.unwrap_or(false);
        let readonly = attrs.readonly.unwrap_or(false);

        let help_text = match &attrs.help_text {
            Some(help_text) => quote! { Some(#help_text.to_owned()) },
            None => quote! { None },
        };

        let (value, options, selected_values) = match &attrs.options {
            Some(options_field) => {
                let options_ident = parse_field_name(options_field);
                let selected_name = attrs.selected.as_deref().unwrap_or(field_name.as_str());
                let selected_ident = parse_field_name(selected_name);
                let selected_ty = field_types.get(selected_name).unwrap_or(&field.ty);

                let options = quote! {
                    #core_path::forms::ChoicesSource::choices(&self.#options_ident)
                };

                if is_vec_type(unwrap_option(selected_ty)) {
                    let selected = if is_option_type(selected_ty) {
                        quote! {
                            self.#selected_ident
                                .as_ref()
                                .map(|values| values.iter().map(|value| value.to_string()).collect())
                                .unwrap_or_default()
                        }
                    } else {
                        quote! {
                            self.#selected_ident
                                .iter()
                                .map(|value| value.to_string())
                                .collect()
                        }
                    };

                    (quote! { String::new() }, options, selected)
                } else {
                    let value = scalar_value_expr(selected_ident, selected_ty);
                    (value, options, quote! { Vec::new() })
                }
            }
            None => {
                let value = scalar_value_expr(ident.clone(), &field.ty);
                (value, quote! { Vec::new() }, quote! { Vec::new() })
            }
        };

        if let Some(options_field) = &attrs.options {
            choice_validations.push(choice_validation(
                field,
                ident,
                attrs.selected.as_ref(),
                options_field,
                field_types,
                core_path,
            )?);
        }

        bound_fields.push(quote! {
            #core_path::forms::BoundField {
                widget: std::sync::Arc::new(#widget_expr),
                id: format!("id_{}", #field_name),
                name: #field_name.to_string(),
                label: #label.to_string(),
                help_text: #help_text,
                value: #value,
                checked: false,
                required: #required,
                disabled: #disabled,
                readonly: #readonly,
                options: #options,
                selected_values: #selected_values,
                errors: self.#errors_field
                    .as_ref()
                    .and_then(|errors| errors.get(#field_name))
                    .map(Vec::as_slice),
            }
        });
    }

    Ok((bound_fields, choice_validations))
}

fn choice_validation(
    field: &Field,
    ident: &syn::Ident,
    selected: Option<&String>,
    options_field: &str,
    field_types: &HashMap<String, Type>,
    core_path: &proc_macro2::TokenStream,
) -> syn::Result<proc_macro2::TokenStream> {
    let field_name = ident.to_string();
    let options_ident = parse_field_name(options_field);
    let selected_name = selected.map(String::as_str).unwrap_or(field_name.as_str());
    let selected_ident = parse_field_name(selected_name);
    let selected_ty = field_types.get(selected_name).unwrap_or(&field.ty);

    let check_value = quote! {
        if !value.is_empty()
            && !choices.iter().any(|(choice, _)| choice == &value)
        {
            let mut error = #core_path::validator::ValidationError::new("invalid-choice");
            error.add_param(std::borrow::Cow::Borrowed("value"), &value);
            errors.push((#field_name, error));
        }
    };

    let body = if is_vec_type(unwrap_option(selected_ty)) {
        if is_option_type(selected_ty) {
            quote! {
                {
                    let choices = #core_path::forms::ChoicesSource::choices(&self.#options_ident);
                    if let Some(values) = &self.#selected_ident {
                        for selected_value in values {
                            let value = selected_value.to_string();
                            #check_value
                        }
                    }
                }
            }
        } else {
            quote! {
                {
                    let choices = #core_path::forms::ChoicesSource::choices(&self.#options_ident);
                    for selected_value in &self.#selected_ident {
                        let value = selected_value.to_string();
                        #check_value
                    }
                }
            }
        }
    } else if is_option_type(selected_ty) {
        quote! {
            {
                let choices = #core_path::forms::ChoicesSource::choices(&self.#options_ident);
                let value = self.#selected_ident
                    .as_ref()
                    .map(|value| value.to_string())
                    .unwrap_or_default();
                #check_value
            }
        }
    } else {
        quote! {
            {
                let choices = #core_path::forms::ChoicesSource::choices(&self.#options_ident);
                let value = self.#selected_ident.to_string();
                #check_value
            }
        }
    };

    Ok(body)
}

fn scalar_value_expr(ident: syn::Ident, ty: &Type) -> proc_macro2::TokenStream {
    let effective = unwrap_option(ty);

    if is_vec_type(effective) {
        // A `Vec` used without options cannot be rendered by a scalar widget.
        // This branch is only reachable when an explicit widget was supplied.
        let values = quote! {
            self.#ident
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join(",")
        };

        if is_option_type(ty) {
            quote! {
                self.#ident
                    .as_ref()
                    .map(|values| {
                        values
                            .iter()
                            .map(|value| value.to_string())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_default()
            }
        } else {
            values
        }
    } else if is_option_type(ty) {
        quote! {
            self.#ident
                .as_ref()
                .map(|value| value.to_string())
                .unwrap_or_default()
        }
    } else {
        quote! { self.#ident.to_string() }
    }
}

fn default_widget_expr(
    ty: &Type,
    has_options: bool,
    core_path: &proc_macro2::TokenStream,
) -> syn::Result<Expr> {
    let effective = unwrap_option(ty);

    if is_vec_type(effective) {
        if has_options {
            return Ok(parse_quote!(#core_path::forms::SelectMultiple::new()));
        }

        return Err(syn::Error::new_spanned(
            ty,
            "a `Vec` field needs either `options = \"field_name\"` or an explicit \
             `#[widget(...)]` expression",
        ));
    }

    if has_options {
        return Ok(parse_quote!(#core_path::forms::Select::new()));
    }

    if let Some(ident) = last_type_ident(effective) {
        match ident.to_string().as_str() {
            "bool" => return Ok(parse_quote!(#core_path::forms::CheckboxInput::new())),
            "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64"
            | "u128" | "usize" | "f32" | "f64" => {
                return Ok(parse_quote!(#core_path::forms::NumberInput::new()));
            }
            _ => {}
        }
    }

    Ok(parse_quote!(#core_path::forms::TextInput::new()))
}

fn last_type_ident(ty: &Type) -> Option<&syn::Ident> {
    match ty {
        Type::Path(type_path) => type_path.path.segments.last().map(|segment| &segment.ident),
        Type::Reference(reference) => last_type_ident(&reference.elem),
        _ => None,
    }
}

fn is_option_type(ty: &Type) -> bool {
    last_type_ident(ty).is_some_and(|ident| ident == "Option")
}

fn is_bool_type(ty: &Type) -> bool {
    last_type_ident(ty).is_some_and(|ident| ident == "bool")
}

fn is_vec_type(ty: &Type) -> bool {
    last_type_ident(ty).is_some_and(|ident| ident == "Vec")
}

fn unwrap_option(ty: &Type) -> &Type {
    if !is_option_type(ty) {
        return ty;
    }

    inner_generic_type(ty).unwrap_or(ty)
}

fn inner_generic_type(ty: &Type) -> Option<&Type> {
    let Type::Path(type_path) = ty else {
        return None;
    };
    let segment = type_path.path.segments.last()?;
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };

    arguments.args.iter().find_map(|argument| match argument {
        GenericArgument::Type(ty) => Some(ty),
        _ => None,
    })
}

fn parse_field_name(name: &str) -> syn::Ident {
    syn::parse_str::<syn::Ident>(name)
        .unwrap_or_else(|_| panic!("`{name}` is not a valid field name"))
}
