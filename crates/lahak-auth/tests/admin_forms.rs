#![cfg(feature = "admin")]

use lahak_auth::admin::forms::{
    AdminGroupForm, AdminUserFormEdit, AdminUserFormNew, AdminUserPasswordForm,
};
use lahak_core::forms::{CsrfProtected, FormErrors, LahakForm};
use lahak_core::widgets::{InputType, WidgetChoices};

#[test]
fn admin_edit_form_decodes_submitted_values() {
    let form: AdminUserFormEdit = serde_html_form::from_str(
        "username=alice&email=alice%40example.com&is_admin=true&is_active=true",
    )
    .unwrap();

    assert_eq!(form.username, "alice");
    assert_eq!(form.email, "alice@example.com");
    assert!(form.is_admin);
    assert!(form.is_active);
}

#[test]
fn admin_edit_form_preserves_multiple_groups() {
    let form: AdminUserFormEdit =
        serde_html_form::from_str("username=alice&email=alice%40example.com&groups=one&groups=two")
            .unwrap();

    assert_eq!(form.groups, ["one", "two"]);
}

#[test]
fn admin_edit_form_ignores_submitted_passwords() {
    let form: AdminUserFormEdit = serde_html_form::from_str(
        "username=alice&email=alice%40example.com&password=secret&password_again=secret",
    )
    .unwrap();

    assert_eq!(form.username, "alice");
    assert_eq!(form.email, "alice@example.com");
}

#[test]
fn admin_edit_form_does_not_render_password_widgets() {
    let form = AdminUserFormEdit::default();
    let widgets = form.get_widgets();

    assert!(widgets.iter().all(|widget| widget.name != "password"));
    assert!(widgets.iter().all(|widget| widget.name != "password_again"));
}

#[test]
fn admin_new_form_renders_password_widgets() {
    let form = AdminUserFormNew::default();
    let widgets = form.get_widgets();

    assert!(widgets.iter().any(|widget| widget.name == "password"));
    assert!(widgets.iter().any(|widget| widget.name == "password_again"));
}

#[test]
fn admin_user_form_renders_group_choices() {
    let form = AdminUserFormEdit {
        group_options: WidgetChoices::new(vec![
            ("one".to_owned(), "One".to_owned()),
            ("two".to_owned(), "Two".to_owned()),
        ]),
        groups: vec!["two".to_owned()],
        ..AdminUserFormEdit::default()
    };

    let widgets = form.get_widgets();
    let groups = widgets
        .iter()
        .find(|widget| widget.name == "groups")
        .expect("groups widget should be rendered");

    assert!(matches!(groups.input_type, InputType::CheckboxMultiple));
    assert_eq!(groups.options, form.group_options.0);
    assert_eq!(groups.selected_values, form.groups);
}

#[test]
fn options_source_is_not_rendered_as_a_widget() {
    for widgets in [
        AdminUserFormNew::default().get_widgets(),
        AdminUserFormEdit::default().get_widgets(),
    ] {
        assert!(widgets.iter().all(|widget| widget.name != "group_options"));
    }
}

#[test]
fn submitted_choices_are_ignored() {
    let form: AdminUserFormEdit = serde_html_form::from_str(
        "username=alice&email=alice%40example.com&group_options=injected",
    )
    .unwrap();

    assert!(form.group_options.0.is_empty());
}

#[test]
fn password_form_requires_matching_passwords() {
    let mut form: AdminUserPasswordForm =
        serde_html_form::from_str("password=secret&password_again=different").unwrap();

    assert!(!form.is_valid());
    assert!(form
        .get_errors()
        .is_some_and(|errors| { errors.contains_key("password_again") }));
}

#[test]
fn admin_password_form_does_not_render_csrf_token_as_a_widget() {
    let form = AdminUserPasswordForm::default();

    assert!(form
        .get_widgets()
        .iter()
        .all(|widget| widget.name != "authentication_token"));
}

#[test]
fn admin_forms_expose_csrf_tokens() {
    let form: AdminGroupForm =
        serde_html_form::from_str("authentication_token=token&name=staff").unwrap();

    assert_eq!(form.authentication_token(), "token");
}

#[test]
fn admin_group_form_does_not_render_csrf_token_as_a_widget() {
    let form = AdminGroupForm::default();

    assert!(form
        .get_widgets()
        .iter()
        .all(|widget| widget.name != "authentication_token"));
}

#[derive(
    Debug, Default, lahak_derive::LahakForm, lahak_derive::CsrfProtected, validator::Validate,
)]
#[lahak_form(errors = "custom_errors")]
#[csrf(field = "token")]
struct CustomReservedFieldsForm {
    #[widget(required = true)]
    name: String,
    token: String,
    custom_errors: Option<FormErrors>,
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct LegitimateErrorsFieldForm {
    errors: String,
    _form_errors: Option<FormErrors>,
}

#[test]
fn lahak_form_reserved_field_names_are_configurable() {
    let mut form = CustomReservedFieldsForm {
        name: "alice".to_owned(),
        token: "token".to_owned(),
        custom_errors: None,
    };

    assert_eq!(form.authentication_token(), "token");

    let widgets = form.get_widgets();
    assert!(widgets.iter().any(|widget| widget.name == "name"));
    assert!(widgets.iter().all(|widget| widget.name != "token"));
    assert!(widgets.iter().all(|widget| widget.name != "custom_errors"));

    form.add_error_to_field("name", &validator::ValidationError::new("required"))
        .unwrap();
    assert!(form
        .get_errors()
        .is_some_and(|errors| errors.contains_key("name")));
}

#[derive(Debug, Default, lahak_derive::LahakForm, validator::Validate)]
struct VecOptionsForm {
    #[widget(input_type = "checkbox-multiple", options = "choices")]
    values: Vec<String>,
    choices: Vec<(String, String)>,
    _form_errors: Option<FormErrors>,
}

#[test]
fn vec_options_source_still_works() {
    let form = VecOptionsForm {
        choices: vec![("one".to_owned(), "One".to_owned())],
        ..VecOptionsForm::default()
    };

    let widgets = form.get_widgets();
    let values = widgets
        .iter()
        .find(|widget| widget.name == "values")
        .expect("values widget should be rendered");

    assert_eq!(values.options, form.choices);
    assert!(widgets.iter().all(|widget| widget.name != "choices"));
}

#[test]
fn lahak_form_only_reserves_the_configured_errors_field() {
    let form = LegitimateErrorsFieldForm {
        errors: "a legitimate field".to_owned(),
        _form_errors: None,
    };

    let widgets = form.get_widgets();
    assert!(widgets.iter().any(|widget| widget.name == "errors"));
    assert!(widgets.iter().all(|widget| widget.name != "_form_errors"));
}
