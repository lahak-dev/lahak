use lahak_derive::{CsrfProtected, LahakForm};
use serde::Deserialize;
use validator::Validate;

use lahak_core::forms::{EmailInput, FormErrors, HiddenInput, PasswordInput};

/// Validates a username using Django's Unicode username rules: letters,
/// digits, and `@/./+/-/_` only.
pub(crate) fn validate_username(username: &str) -> Result<(), validator::ValidationError> {
    if username
        .chars()
        .all(|ch| ch.is_alphanumeric() || matches!(ch, '@' | '.' | '+' | '-' | '_'))
    {
        Ok(())
    } else {
        Err(validator::ValidationError::new("username"))
    }
}

/// Struct for validating and saving new users
#[derive(Validate)]
pub struct NewUserForm {
    #[validate(length(min = 3, max = 150), custom(function = "validate_username"))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    #[validate(length(min = 8, max = 1024))]
    pub password: String,
    #[validate(must_match(other = "password"), length(min = 8, max = 1024))]
    pub password_again: String,
    pub is_admin: bool,
    pub is_superuser: bool,
}

impl std::fmt::Debug for NewUserForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewUserForm")
            .field("username", &self.username)
            .field("email", &self.email)
            .field("password", &"<redacted>")
            .field("password_again", &"<redacted>")
            .field("is_admin", &self.is_admin)
            .field("is_superuser", &self.is_superuser)
            .finish()
    }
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
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate, Clone)]
pub struct LoginForm {
    pub authentication_token: String,
    #[widget(HiddenInput::new())]
    #[serde(default)]
    pub next: String,
    #[validate(length(min = 1, max = 150))]
    pub username: String,
    #[widget(PasswordInput::new())]
    #[validate(length(min = 1, max = 1024))]
    pub password: String,
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

impl std::fmt::Debug for LoginForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginForm")
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .finish_non_exhaustive()
    }
}

// Form used to request a password reset email.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate, Clone)]
pub struct PasswordResetRequestForm {
    pub authentication_token: String,
    #[widget(EmailInput::new().attr("autocomplete", "email"))]
    #[validate(length(max = 254), email)]
    pub email: String,
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

// Form used to choose a new password after following a reset link.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate, Clone)]
pub struct PasswordResetForm {
    pub authentication_token: String,
    #[widget(HiddenInput::new())]
    #[serde(default)]
    pub token: String,
    #[widget(PasswordInput::new().attr("autocomplete", "new-password"))]
    #[validate(length(min = 8, max = 1024))]
    pub password: String,
    #[widget(PasswordInput::new().attr("autocomplete", "new-password"))]
    #[validate(must_match(other = "password"), length(min = 8, max = 1024))]
    pub password_again: String,
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

impl std::fmt::Debug for PasswordResetForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordResetForm")
            .field("password", &"<redacted>")
            .field("password_again", &"<redacted>")
            .finish_non_exhaustive()
    }
}
