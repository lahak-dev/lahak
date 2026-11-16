use lahak_derive::LahakForm;
use serde::Deserialize;
use validator::Validate;

use lahak_core::forms::{CsrfProtected, FormErrors};

/// Admin form for creating a new user
#[derive(LahakForm, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserFormNew {
    #[widget(skip)]
    pub authentication_token: String,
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
    pub is_active: bool,
    #[widget(
        input_type = "checkbox-multiple",
        label = "Groups",
        options = "group_options"
    )]
    pub groups: Vec<String>,
    #[widget(skip)]
    #[serde(skip)]
    pub group_options: Vec<(String, String)>,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

/// Admin form for editing an existing user.
///
/// Passwords are intentionally absent: changing a user's password has its own
/// admin page so they are never edited (or displayed) as part of the profile.
#[derive(LahakForm, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserFormEdit {
    #[widget(skip)]
    pub authentication_token: String,
    #[validate(length(min = 3, max = 250))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
    #[widget(
        input_type = "checkbox-multiple",
        label = "Groups",
        options = "group_options"
    )]
    pub groups: Vec<String>,
    #[widget(skip)]
    #[serde(skip)]
    pub group_options: Vec<(String, String)>,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

impl CsrfProtected for AdminUserFormNew {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
}

impl CsrfProtected for AdminUserFormEdit {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
}

/// Admin form for changing an existing user's password.
#[derive(LahakForm, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserPasswordForm {
    #[widget(skip)]
    pub authentication_token: String,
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
    #[widget(skip)]
    pub authentication_token: String,
    #[validate(length(min = 1, max = 250))]
    pub name: String,
    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}

impl CsrfProtected for AdminUserPasswordForm {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
}

impl CsrfProtected for AdminGroupForm {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
}
