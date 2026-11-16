use std::fmt::Display;

use askama::Template;
use serde::{Deserialize, Deserializer};
use validator::ValidationError;

use super::extractors::TemplateMeta;
use crate::i18n;

#[derive(Default, Debug, Clone)]
pub enum InputType {
    #[default]
    Text,
    Password,
    Checkbox,
    Radio,
    Submit,
    Reset,
    Button,
    Hidden,
    Image,
    File,
    SelectMultiple,
    CheckboxMultiple,
    /// Just to hold global form errors
    Global,
}

// TODO: Implement all input types
impl From<&str> for InputType {
    fn from(type_name: &str) -> Self {
        match type_name {
            "text" => InputType::Text,
            "password" => InputType::Password,
            "checkbox" => InputType::Checkbox,
            "radio" => InputType::Radio,
            "submit" => InputType::Submit,
            "reset" => InputType::Reset,
            "button" => InputType::Button,
            "hidden" => InputType::Hidden,
            "image" => InputType::Image,
            "file" => InputType::File,
            "select-multiple" => InputType::SelectMultiple,
            "checkbox-multiple" => InputType::CheckboxMultiple,
            _ => InputType::Text,
        }
    }
}

impl Display for InputType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let val = match self {
            InputType::Text => "text",
            InputType::Password => "password",
            InputType::Checkbox => "checkbox",
            InputType::Radio => "radio",
            InputType::Submit => "submit",
            InputType::Reset => "reset",
            InputType::Button => "button",
            InputType::Hidden => "hidden",
            InputType::Image => "image",
            InputType::File => "file",
            InputType::Global => "__global__",
            InputType::SelectMultiple => "select-multiple",
            InputType::CheckboxMultiple => "checkbox-multiple",
        };
        write!(f, "{val}")
    }
}

/// Choices for a multiple-choice widget, populated by the application (usually
/// from the database), never by submitted form data.
///
/// Deserialization always yields an empty list, so the field does not need
/// `#[serde(skip)]`. The `LahakForm` derive also excludes it from rendering
/// when it is named by `#[widget(options = "...")]`.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct WidgetChoices(pub Vec<(String, String)>);

impl WidgetChoices {
    pub fn new(choices: impl Into<Vec<(String, String)>>) -> Self {
        Self(choices.into())
    }
}

impl From<Vec<(String, String)>> for WidgetChoices {
    fn from(choices: Vec<(String, String)>) -> Self {
        Self(choices)
    }
}

impl<'de> Deserialize<'de> for WidgetChoices {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Consume and discard whatever the client sent for this key.
        serde::de::IgnoredAny::deserialize(deserializer)?;
        Ok(Self::default())
    }
}

/// A type usable as the source named by `#[widget(options = "...")]`.
pub trait WidgetOptionsSource {
    fn widget_options(&self) -> Vec<(String, String)>;
}

impl WidgetOptionsSource for Vec<(String, String)> {
    fn widget_options(&self) -> Vec<(String, String)> {
        self.clone()
    }
}

impl WidgetOptionsSource for WidgetChoices {
    fn widget_options(&self) -> Vec<(String, String)> {
        self.0.clone()
    }
}

#[derive(Default, Debug, Clone)]
pub struct Widget<'a> {
    pub id: String,
    pub name: String,
    pub label: String,
    pub input_type: InputType,
    pub value: String,
    pub checked: bool,
    pub disabled: bool,
    pub readonly: bool,
    pub required: bool,
    pub errors: Option<&'a Vec<ValidationError>>,
    pub options: Vec<(String, String)>,
    pub selected_values: Vec<String>,
}

impl Widget<'_> {
    pub fn has_errors(&self) -> bool {
        self.errors.is_some() && !self.errors.as_ref().unwrap().is_empty()
    }

    pub fn get_errors(&self) -> Option<&Vec<ValidationError>> {
        if self.errors.is_some() && !self.errors.as_ref().unwrap().is_empty() {
            self.errors
        } else {
            None
        }
    }

    pub fn render(&self, meta: &TemplateMeta) -> String {
        match self.input_type {
            InputType::Global => render_with_meta(&GlobalTemplate { widget: self, meta }, meta),
            InputType::Hidden => HiddenTemplate { widget: self }.render().unwrap(),
            InputType::Checkbox => render_with_meta(&CheckboxTemplate { widget: self, meta }, meta),
            InputType::SelectMultiple => {
                render_with_meta(&SelectMultipleTemplate { widget: self, meta }, meta)
            }
            InputType::CheckboxMultiple => {
                render_with_meta(&CheckboxMultipleTemplate { widget: self, meta }, meta)
            }
            _ => render_with_meta(&InputTemplate { widget: self, meta }, meta),
        }
    }
}

fn render_with_meta<T: Template>(template: &T, meta: &TemplateMeta) -> String {
    let values = [("meta", meta as &dyn std::any::Any)];
    template.render_with_values(&values).unwrap()
}

#[derive(Template)]
#[template(path = "form/_global.html")]
struct GlobalTemplate<'a> {
    widget: &'a Widget<'a>,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_hidden.html")]
struct HiddenTemplate<'a> {
    widget: &'a Widget<'a>,
}

#[derive(Template)]
#[template(path = "form/_input.html")]
struct InputTemplate<'a> {
    widget: &'a Widget<'a>,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_checkbox.html")]
struct CheckboxTemplate<'a> {
    widget: &'a Widget<'a>,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_select_multiple.html")]
struct SelectMultipleTemplate<'a> {
    widget: &'a Widget<'a>,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_checkbox_multiple.html")]
struct CheckboxMultipleTemplate<'a> {
    widget: &'a Widget<'a>,
    meta: &'a TemplateMeta,
}
