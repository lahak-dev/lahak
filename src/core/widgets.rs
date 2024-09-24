use std::fmt::Display;

use validator::ValidationError;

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
        };
        write!(f, "{}", val)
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
}

impl<'a> Widget<'a> {
    pub fn has_errors(&self) -> bool {
        self.errors.is_some() && !self.errors.as_ref().unwrap().is_empty()
    }
}
