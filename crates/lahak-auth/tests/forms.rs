use lahak_auth::forms::LoginForm;
use lahak_core::forms::{CsrfProtected, LahakForm};

#[test]
fn login_form_decodes_submitted_values() {
    let form: LoginForm =
        serde_urlencoded::from_str("authentication_token=token&username=alice&password=secret")
            .unwrap();

    assert_eq!(form.username, "alice");
    assert_eq!(form.password, "secret");
    assert_eq!(form.authentication_token(), "token");
    assert!(form.get_errors().is_none());
}
