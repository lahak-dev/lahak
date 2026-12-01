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
    /// Login name.
    #[validate(length(min = 3, max = 150), custom(function = "validate_username"))]
    pub username: String,
    /// Email address.
    #[validate(email)]
    pub email: String,
    /// Initial password.
    #[validate(length(min = 8, max = 1024))]
    pub password: String,
    /// Password confirmation.
    #[validate(must_match(other = "password"), length(min = 8, max = 1024))]
    pub password_again: String,
    /// Whether the account may enter the admin site.
    pub is_admin: bool,
    /// Whether the account has unrestricted admin access.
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
    /// Build a new-user form. A superuser is always also an admin.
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

/// Login form.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate, Clone)]
pub struct LoginForm {
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// URL to return to after a successful login.
    #[widget(HiddenInput::new())]
    #[serde(default)]
    pub next: String,
    /// Login name.
    #[validate(length(min = 1, max = 150))]
    pub username: String,
    /// Password.
    #[widget(PasswordInput::new())]
    #[validate(length(min = 1, max = 1024))]
    pub password: String,
    /// Validation errors collected by the form.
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

/// Form used to request a password reset email.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate, Clone)]
pub struct PasswordResetRequestForm {
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// Email address to send the reset link to.
    #[widget(EmailInput::new().attr("autocomplete", "email"))]
    #[validate(length(max = 254), email)]
    pub email: String,
    /// Validation errors collected by the form.
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

/// Form used to choose a new password after following a reset link.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate, Clone)]
pub struct PasswordResetForm {
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// Single-use password reset token.
    #[widget(HiddenInput::new())]
    #[serde(default)]
    pub token: String,
    /// New password.
    #[widget(PasswordInput::new().attr("autocomplete", "new-password"))]
    #[validate(length(min = 8, max = 1024))]
    pub password: String,
    /// Password confirmation.
    #[widget(PasswordInput::new().attr("autocomplete", "new-password"))]
    #[validate(must_match(other = "password"), length(min = 8, max = 1024))]
    pub password_again: String,
    /// Validation errors collected by the form.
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
