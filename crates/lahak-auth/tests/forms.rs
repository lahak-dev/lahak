use lahak_auth::forms::{LoginForm, NewUserForm};
use lahak_core::forms::CsrfProtected;
use lahak_core::forms::{
    CheckboxInput, CheckboxSelectMultiple, FilteredSelectMultiple, FormErrors, LahakForm,
    NumberInput, SelectMultiple, TextInput,
};
use validator::Validate;

#[test]
fn new_user_form_accepts_django_username_characters() {
    let form = NewUserForm::new(
        "alice+admin@example.com",
        "alice@example.com",
        "password1",
        "password1",
        false,
        false,
    );

    assert!(form.validate().is_ok());
}

#[test]
fn new_user_form_rejects_other_username_characters() {
    let form = NewUserForm::new(
        "alice admin",
        "alice@example.com",
        "password1",
        "password1",
        false,
        false,
    );

    let errors = form.validate().unwrap_err();
    assert!(errors.field_errors().contains_key("username"));
}

#[test]
fn login_form_decodes_submitted_values() {
    let form: LoginForm =
        serde_html_form::from_str("authentication_token=token&username=alice&password=secret")
            .unwrap();

    assert_eq!(form.username, "alice");
    assert_eq!(form.password, "secret");
    assert_eq!(form.authentication_token(), "token");
    assert!(form.errors().is_none());
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct InferForm {
    #[widget(help_text = "name-help")]
    name: String,
    nickname: Option<String>,
    age: u32,
    active: bool,
    _form_errors: Option<FormErrors>,
}

#[test]
fn widgets_and_required_are_inferred_from_field_types() {
    let form = InferForm::default();
    let fields = form.fields();

    let name = fields.iter().find(|field| field.name == "name").unwrap();
    assert_eq!(name.widget.name(), "TextInput");
    assert!(name.required);
    assert_eq!(name.help_text.as_deref(), Some("name-help"));

    let nickname = fields
        .iter()
        .find(|field| field.name == "nickname")
        .unwrap();
    assert_eq!(nickname.widget.name(), "TextInput");
    assert!(!nickname.required);

    let age = fields.iter().find(|field| field.name == "age").unwrap();
    assert_eq!(age.widget.name(), "NumberInput");

    let active = fields.iter().find(|field| field.name == "active").unwrap();
    assert_eq!(active.widget.name(), "CheckboxInput");
    assert!(!active.required);
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct RequiredCheckboxForm {
    #[widget(required = true)]
    accepted: bool,
    _form_errors: Option<FormErrors>,
}

#[test]
fn bool_fields_can_be_explicitly_required() {
    let form = RequiredCheckboxForm::default();
    let accepted = form
        .fields()
        .into_iter()
        .find(|field| field.name == "accepted")
        .unwrap();

    assert!(accepted.required);
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct ChoiceForm {
    #[widget(SelectMultiple::new(), options = "choices")]
    values: Vec<String>,
    choices: Vec<(String, String)>,
    _form_errors: Option<FormErrors>,
}

#[test]
fn choice_values_are_validated_against_options() {
    let mut form = ChoiceForm {
        values: vec!["one".to_owned()],
        choices: vec![("one".to_owned(), "One".to_owned())],
        ..ChoiceForm::default()
    };

    assert!(form.is_valid());

    let mut form = ChoiceForm {
        values: vec!["injected".to_owned()],
        choices: vec![("one".to_owned(), "One".to_owned())],
        ..ChoiceForm::default()
    };

    assert!(!form.is_valid());
    assert!(form
        .errors()
        .is_some_and(|errors| errors.contains_key("values")));
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct CheckboxChoiceForm {
    #[widget(CheckboxSelectMultiple::new(), options = "choices")]
    values: Vec<String>,
    choices: Vec<(String, String)>,
    _form_errors: Option<FormErrors>,
}

#[test]
fn checkbox_multiple_choice_values_are_validated() {
    let mut form = CheckboxChoiceForm {
        values: vec!["injected".to_owned()],
        choices: vec![("one".to_owned(), "One".to_owned())],
        ..CheckboxChoiceForm::default()
    };

    assert!(!form.is_valid());
}

#[test]
fn inferred_widget_types_are_exposed_by_the_form() {
    // Keep the imports used by the assertions above explicit; this also checks
    // that the common widget types are re-exported from `lahak_core::forms`.
    let _: TextInput = TextInput::new();
    let _: CheckboxInput = CheckboxInput::new();
    let _: NumberInput = NumberInput::new();
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct FilteredChoiceForm {
    #[widget(FilteredSelectMultiple::new(), options = "choices")]
    values: Vec<String>,
    choices: Vec<(String, String)>,
    _form_errors: Option<FormErrors>,
}

#[test]
fn filtered_multiple_choice_values_are_validated() {
    let mut form = FilteredChoiceForm {
        values: vec!["one".to_owned()],
        choices: vec![("one".to_owned(), "One".to_owned())],
        ..FilteredChoiceForm::default()
    };

    assert!(form.is_valid());

    let mut form = FilteredChoiceForm {
        values: vec!["injected".to_owned()],
        choices: vec![("one".to_owned(), "One".to_owned())],
        ..FilteredChoiceForm::default()
    };

    assert!(!form.is_valid());
    assert!(form
        .errors()
        .is_some_and(|errors| errors.contains_key("values")));

    let fields = form.fields();
    let values = fields.iter().find(|field| field.name == "values").unwrap();
    assert_eq!(values.widget.name(), "FilteredSelectMultiple");
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct SelectedOverrideForm {
    #[widget(SelectMultiple::new(), options = "choices", selected = "chosen")]
    display: String,
    #[widget(skip)]
    chosen: Vec<String>,
    choices: Vec<(String, String)>,
    _form_errors: Option<FormErrors>,
}

#[test]
fn selected_override_uses_the_selected_field_type() {
    let form = SelectedOverrideForm {
        chosen: vec!["one".to_owned()],
        choices: vec![("one".to_owned(), "One".to_owned())],
        ..SelectedOverrideForm::default()
    };

    assert!(form.display.is_empty());

    let fields = form.fields();
    let display = fields.iter().find(|field| field.name == "display").unwrap();

    assert!(display.value.is_empty());
    assert_eq!(display.selected_values, form.chosen);
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct ScalarChoiceForm {
    #[widget(options = "choices")]
    value: String,
    choices: Vec<(String, String)>,
    _form_errors: Option<FormErrors>,
}

#[test]
fn scalar_choice_fields_default_to_select() {
    let form = ScalarChoiceForm::default();
    let fields = form.fields();
    let value = fields.iter().find(|field| field.name == "value").unwrap();

    assert_eq!(value.widget.name(), "Select");
}
