use heck::ToKebabCase;
use validator::{Validate, ValidationError};

use super::widgets::Widget;

pub trait LahakForm: Validate {
    fn get_widgets(&self) -> Vec<Widget>;
    fn add_error_to_field(&mut self, field: &str, error: &ValidationError) -> Result<(), String>;
}

/// Transforms [ValidationError] error code to fluent translatable key
pub fn convert_error_to_fluent(error: &ValidationError) -> ValidationError {
    let mut cloned = (*error).clone();
    let kebab = &*error_to_fluent_keystring(error).to_kebab_case();
    cloned.code = format!("validate-{}", kebab).into();
    cloned
}

/// helper function mapping validator's error code to translateable fluent key
fn error_to_fluent_keystring(error: &ValidationError) -> String {
    let code = error.code.as_ref();
    match code {
        "length" => {
            let (has_min, has_max) = (
                error.params.contains_key("min"),
                error.params.contains_key("max"),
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
