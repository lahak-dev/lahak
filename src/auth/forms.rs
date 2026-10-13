use lahak_derive::LahakForm;
use serde::Deserialize;
use validator::Validate;

use crate::core::forms::FormErrors;

/// Struct for validating and saving new users
#[derive(Debug, Validate)]
pub struct NewUserForm {
    #[validate(length(min = 3, max = 250))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    #[validate(length(min = 4))]
    pub password: String,
    #[validate(must_match(other = "password"), length(min = 4))]
    pub password_again: String,
    pub is_admin: bool,
    pub is_superuser: bool,
}

impl NewUserForm {
    pub fn new<S: Into<String>>(
        username: S,
        email: S,
        password: S,
        password_again: S,
        is_admin: bool,
        is_superuser: bool,
    ) -> Self {
        let is_admin = is_admin || is_superuser;
        Self {
            username: username.into(),
            email: email.into(),
            password: password.into(),
            password_again: password_again.into(),
            is_admin,
            is_superuser,
        }
    }
}

// Form used for login
#[derive(LahakForm, Deserialize, Default, Validate, Debug, Clone)]
pub struct LoginForm {
    #[widget(input_type = "hidden")]
    pub authentication_token: String,
    #[widget(required = true)]
    pub username: String,
    #[widget(input_type = "password")]
    pub password: String,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

/// Admin form for creating a new user
#[derive(LahakForm, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserFormNew {
    #[validate(length(min = 3, max = 250))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    #[widget(input_type = "password")]
    #[validate(length(min = 4))]
    pub password: String,
    #[widget(input_type = "password")]
    #[validate(must_match(other = "password"), length(min = 4))]
    pub password_again: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

/// Admin form for editding an existing user
#[derive(LahakForm, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserFormEdit {
    #[validate(length(min = 3, max = 250))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

/// Admin form for changing an existing user's password.
#[derive(LahakForm, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserPasswordForm {
    #[widget(input_type = "password")]
    #[validate(length(min = 4))]
    pub password: String,
    #[widget(input_type = "password")]
    #[validate(must_match(other = "password"), length(min = 4))]
    pub password_again: String,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

/// Admin form for creating and editing a group.
#[derive(LahakForm, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminGroupForm {
    #[validate(length(min = 1, max = 250))]
    pub name: String,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

#[cfg(test)]
mod tests {
    use super::{AdminUserFormEdit, AdminUserPasswordForm};
    use crate::core::forms::LahakForm;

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
        assert!(!form.is_superuser);
    }

    #[test]
    fn password_form_requires_matching_passwords() {
        let mut form: AdminUserPasswordForm =
            serde_urlencoded::from_str("password=secret&password_again=different").unwrap();

        assert!(!form.is_valid());
        assert!(form.has_errors());
    }
}
