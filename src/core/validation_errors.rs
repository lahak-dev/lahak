use heck::ToKebabCase;
use std::collections::HashMap;
use validator::{ValidationError, ValidationErrors};

pub type ValidationErrorsMap<'a> = HashMap<&'a str, Vec<ValidationError>>;

/// Converts [ValidationErrors] to [HashMap], converting error codes to fluent
/// translations with kebab case.
///
/// # Arguments
///
/// * `errors` - The [ValidationErrors] returned from `validate()` method
pub fn validation_errors_as_hashmap(errors: &ValidationErrors) -> ValidationErrorsMap {
    let field_errors = errors.field_errors();
    let form_errors: HashMap<_, Vec<ValidationError>> = field_errors
        .iter()
        .map(|(field, field_errors)| {
            let transformed_errors = field_errors
                .iter()
                .map(|error| {
                    let mut cloned = (*error).clone();
                    let kebab = &*error_to_fluent_keystring(error).to_kebab_case();
                    cloned.code = format!("validate-{}", kebab).into();
                    cloned
                })
                .collect::<Vec<_>>();
            (*field, transformed_errors)
        })
        .collect();
    form_errors
}

fn error_to_fluent_keystring(error: &ValidationError) -> String {
    let code = error.code.as_ref();
    match code {
        "length" => {
            let (has_min, has_max) = (
                error.params.get("min").is_some(),
                error.params.get("max").is_some(),
            );
            match (has_min, has_max) {
                (true, false) => "length-min".into(),
                (false, true) => "length-max".into(),
                (true, true) => "length-min-max".into(),
                _ => code.into(),
            }
        }
        _ => code.into(),
    }
}
