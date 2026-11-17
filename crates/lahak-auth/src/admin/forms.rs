use lahak_derive::{CsrfProtected, LahakForm};
use serde::Deserialize;
use validator::Validate;

use lahak_core::forms::{CheckboxSelectMultiple, Choices, FormErrors, PasswordInput};

/// Admin form for creating a new user
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserFormNew {
    pub authentication_token: String,
    #[validate(length(min = 3, max = 250))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    #[widget(PasswordInput::new())]
    #[validate(length(min = 4))]
    pub password: String,
    #[widget(PasswordInput::new())]
    #[validate(must_match(other = "password"), length(min = 4))]
    pub password_again: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
    #[widget(
        CheckboxSelectMultiple::new(),
        label = "Groups",
        options = "group_options",
        required = false
    )]
    pub groups: Vec<String>,
    pub group_options: Choices,
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

/// Admin form for editing an existing user.
///
/// Passwords are intentionally absent: changing a user's password has its own
/// admin page so they are never edited (or displayed) as part of the profile.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserFormEdit {
    pub authentication_token: String,
    #[validate(length(min = 3, max = 250))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
    #[widget(
        CheckboxSelectMultiple::new(),
        label = "Groups",
        options = "group_options",
        required = false
    )]
    pub groups: Vec<String>,
    pub group_options: Choices,
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

/// Admin form for changing an existing user's password.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserPasswordForm {
    pub authentication_token: String,
    #[widget(PasswordInput::new())]
    #[validate(length(min = 4))]
    pub password: String,
    #[widget(PasswordInput::new())]
    #[validate(must_match(other = "password"), length(min = 4))]
    pub password_again: String,
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

/// Admin form for creating and editing a group.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminGroupForm {
    pub authentication_token: String,
    #[validate(length(min = 1, max = 250))]
    pub name: String,
    #[widget(
        CheckboxSelectMultiple::new(),
        label = "Permissions",
        options = "permission_options",
        required = false
    )]
    pub permissions: Vec<String>,
    pub permission_options: Choices,
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}
