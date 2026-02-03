use heck::ToKebabCase;
use std::any::Any;
use std::collections::HashMap;
use validator::{Validate, ValidationError};

use super::widgets::Widget;

// Type for the form errors
pub type FormErrors = HashMap<String, Vec<validator::ValidationError>>;

pub trait LahakForm: Validate + Send + Any {
    fn get_widgets(&self) -> Vec<Widget<'_>>;
    fn add_error_to_field(&mut self, field: &str, error: &ValidationError) -> Result<(), String>;
    fn get_errors(&self) -> Option<&FormErrors>;

    /// Deserialize form data from URL-encoded string
    fn from_form_data(data: &str) -> Result<Self, Box<dyn std::error::Error>>
    where
        Self: Sized;

    /// Deserialize form data from URL-encoded bytes
    fn from_form_bytes(data: &[u8]) -> Result<Self, Box<dyn std::error::Error>>
    where
        Self: Sized;

    /// Returns true if the form has any validation errors
    fn has_errors(&self) -> bool {
        self.get_errors().is_some_and(|errors| !errors.is_empty())
    }

    fn is_valid(&mut self) -> bool {
        if !self.has_errors() {
            // not validated yet, or all valid (in that case we shouldn't check again but leave it
            // for now)
            let validation_result = self.validate();
            if let Err(validation_errors) = validation_result {
                for (field, error) in validation_errors.field_errors() {
                    for e in error {
                        self.add_error_to_field(&field, e).unwrap();
                    }
                }
            }
        }
        !self.has_errors()
    }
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
