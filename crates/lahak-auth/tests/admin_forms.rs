#![cfg(feature = "admin")]

use lahak_auth::admin::forms::{AdminGroupForm, AdminUserFormEdit, AdminUserPasswordForm};
use lahak_core::forms::{CsrfProtected, LahakForm};

#[test]
fn admin_edit_form_decodes_submitted_values() {
    let form: AdminUserFormEdit = serde_urlencoded::from_str(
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
    let form: AdminUserFormEdit = serde_urlencoded::from_str(
        "username=alice&email=alice%40example.com&groups=one&groups=two",
    )
    .unwrap();

    assert_eq!(form.groups, ["one", "two"]);
}

#[test]
fn password_form_requires_matching_passwords() {
    let mut form: AdminUserPasswordForm =
        serde_urlencoded::from_str("password=secret&password_again=different").unwrap();

    assert!(!form.is_valid());
    assert!(form
        .get_errors()
        .is_some_and(|errors| { errors.contains_key("password_again") }));
}

#[test]
fn admin_forms_expose_csrf_tokens() {
    let form: AdminGroupForm =
        serde_urlencoded::from_str("authentication_token=token&name=staff").unwrap();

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
