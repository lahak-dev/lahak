use heck::ToKebabCase;
use serde::Deserialize;
use std::any::Any;
use std::collections::HashMap;
use validator::{Validate, ValidationError};

use crate::extractors::TemplateMeta;

pub mod widgets;

pub use widgets::{
    render_non_field_errors, Attrs, BoundField, CheckboxInput, CheckboxSelectMultiple, Choices,
    ChoicesSource, ColorInput, DateInput, DateTimeInput, DisplayText, EmailInput, FileInput,
    HiddenInput, Media, NumberInput, PasswordInput, RadioSelect, RangeInput, SearchInput, Select,
    SelectMultiple, TelInput, TextInput, Textarea, TimeInput, URLInput, Widget,
};

// Type for the form errors
pub type FormErrors = HashMap<String, Vec<validator::ValidationError>>;

#[derive(Deserialize)]
pub struct CsrfForm {
    pub authentication_token: String,
}

pub trait CsrfProtected {
    fn authentication_token(&self) -> &str;
}

impl CsrfProtected for CsrfForm {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
}

pub trait LahakForm: Validate + Send + Any {
    /// Return one bound field per rendered form field.
    fn fields(&self) -> Vec<BoundField<'_>>;

    fn add_error_to_field(&mut self, field: &str, error: &ValidationError) -> Result<(), String>;

    fn errors(&self) -> Option<&FormErrors>;

    /// Errors that are not associated with a field.
    ///
    /// The error map uses the reserved `__global__` key for this purpose.
    fn non_field_errors(&self) -> Option<&[ValidationError]> {
        self.errors()
            .and_then(|errors| errors.get("__global__"))
            .map(Vec::as_slice)
    }

    /// Returns true if the form has any validation errors.
    fn has_errors(&self) -> bool {
        self.errors().is_some_and(|errors| !errors.is_empty())
    }

    /// Validate the form and record any errors in its error map.
    fn is_valid(&mut self) -> bool {
        if !self.has_errors() {
            if let Err(validation_errors) = self.validate() {
                for (field, error) in validation_errors.field_errors() {
                    for e in error {
                        self.add_error_to_field(&field, e).unwrap();
                    }
                }
            }

            for (field, error) in self.validate_choices() {
                self.add_error_to_field(field, &error).unwrap();
            }
        }
        !self.has_errors()
    }

    /// Validate values selected from a `Choice` source.
    ///
    /// Derived forms override this when a field declares
    /// `#[widget(options = "...")]`.
    fn validate_choices(&self) -> Vec<(&'static str, ValidationError)> {
        Vec::new()
    }

    /// Render the form-level error block.
    fn render_non_field_errors(&self, meta: &TemplateMeta) -> String {
        self.non_field_errors()
            .map(|errors| widgets::render_non_field_errors(errors, meta))
            .unwrap_or_default()
    }

    /// Collect the media declared by the form's widgets.
    fn media(&self) -> Media {
        self.fields()
            .iter()
            .fold(Media::default(), |media, field| media.merge(field.media()))
    }

    /// Whether the form contains a file upload widget.
    fn is_multipart(&self) -> bool {
        self.fields().iter().any(BoundField::is_multipart)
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
