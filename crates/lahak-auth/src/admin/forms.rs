use lahak_derive::{CsrfProtected, LahakForm};
use serde::Deserialize;
use validator::Validate;

use crate::forms::validate_username;
use lahak_core::forms::{CheckboxSelectMultiple, Choices, DisplayText, FormErrors, PasswordInput};

/// Admin form for creating a new user.
///
/// Mirrors Django's minimal add form: the account details are entered here and
/// the permission flags, groups, and direct permissions are managed on the edit
/// page.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate)]
#[serde(default)]
pub struct AdminUserFormNew {
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// Login name for the new user.
    #[widget(help_text = "username-help")]
    #[validate(length(min = 3, max = 150), custom(function = "validate_username"))]
    pub username: String,
    /// Email address for the new user.
    #[validate(email)]
    pub email: String,
    /// Initial password.
    #[widget(PasswordInput::new())]
    #[validate(length(min = 8, max = 1024))]
    pub password: String,
    /// Password confirmation.
    #[widget(PasswordInput::new())]
    #[validate(must_match(other = "password"), length(min = 8, max = 1024))]
    pub password_again: String,
    // Not rendered. They are still decoded so an injected privilege flag is
    // rejected by `authorize` instead of being silently ignored.
    /// Staff flag decoded from the request and rejected unless authorized.
    #[widget(skip)]
    pub is_admin: bool,
    /// Superuser flag decoded from the request and rejected unless authorized.
    #[widget(skip)]
    pub is_superuser: bool,
    /// Validation errors collected by the form.
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

impl std::fmt::Debug for AdminUserFormNew {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminUserFormNew")
            .field("username", &self.username)
            .field("email", &self.email)
            .field("password", &"<redacted>")
            .field("password_again", &"<redacted>")
            .field("is_admin", &self.is_admin)
            .field("is_superuser", &self.is_superuser)
            .finish_non_exhaustive()
    }
}

/// Admin form for editing an existing user.
///
/// The password is shown as a read-only placeholder with a link to the separate
/// password form; it is never edited (or displayed) here.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminUserFormEdit {
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// Login name.
    #[widget(help_text = "username-help")]
    #[validate(length(min = 3, max = 150), custom(function = "validate_username"))]
    pub username: String,
    /// Email address.
    #[widget(label = "email-address")]
    #[validate(email)]
    pub email: String,
    /// Given name.
    #[widget(required = false)]
    #[validate(length(max = 150))]
    pub first_name: String,
    /// Family name.
    #[widget(required = false)]
    #[validate(length(max = 150))]
    pub last_name: String,
    /// Whether the account may log in.
    #[widget(label = "active", help_text = "is-active-help")]
    pub is_active: bool,
    /// Whether the account may enter the admin site.
    #[widget(label = "staff-status", help_text = "is-staff-help")]
    pub is_admin: bool,
    /// Whether the account has unrestricted admin access.
    #[widget(label = "superuser-status", help_text = "is-superuser-help")]
    pub is_superuser: bool,
    #[widget(
        CheckboxSelectMultiple::new(),
        label = "groups",
        options = "group_options",
        help_text = "groups-help",
        required = false
    )]
    /// Group names the user belongs to.
    pub groups: Vec<String>,
    /// Available group choices.
    pub group_options: Choices,
    #[widget(
        CheckboxSelectMultiple::new(),
        label = "user-permissions",
        options = "permission_options",
        help_text = "user-permissions-help",
        required = false
    )]
    /// Direct permissions granted to the user.
    pub user_permissions: Vec<String>,
    /// Available permission choices.
    pub permission_options: Choices,
    #[serde(skip)]
    #[widget(
        DisplayText::new().link(self.password_change_url.clone(), "change-password-link"),
        label = "password",
        help_text = "password-help"
    )]
    /// Read-only password placeholder with a change-password link.
    pub password_display: String,
    /// URL of the password change page.
    #[serde(skip)]
    #[widget(skip)]
    pub password_change_url: String,
    /// Formatted last-login timestamp.
    #[serde(skip)]
    #[widget(DisplayText::new(), label = "last-login")]
    pub last_login_display: String,
    /// Formatted account creation timestamp.
    #[serde(skip)]
    #[widget(DisplayText::new(), label = "date-joined")]
    pub date_joined_display: String,
    /// Validation errors collected by the form.
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

/// Admin form for changing an existing user's password.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Validate)]
#[serde(default)]
pub struct AdminUserPasswordForm {
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// New password.
    #[widget(PasswordInput::new())]
    #[validate(length(min = 8, max = 1024))]
    pub password: String,
    /// Password confirmation.
    #[widget(PasswordInput::new())]
    #[validate(must_match(other = "password"), length(min = 8, max = 1024))]
    pub password_again: String,
    /// Validation errors collected by the form.
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

impl std::fmt::Debug for AdminUserPasswordForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminUserPasswordForm")
            .field("password", &"<redacted>")
            .field("password_again", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// Admin form for creating and editing a group.
#[derive(LahakForm, CsrfProtected, Deserialize, Default, Debug, Validate)]
#[serde(default)]
pub struct AdminGroupForm {
    /// CSRF token submitted with the form.
    pub authentication_token: String,
    /// Group name.
    #[validate(length(min = 1, max = 250))]
    pub name: String,
    #[widget(
        CheckboxSelectMultiple::new(),
        label = "permissions",
        options = "permission_options",
        required = false
    )]
    /// Permissions granted to the group.
    pub permissions: Vec<String>,
    /// Available permission choices.
    pub permission_options: Choices,
    /// Validation errors collected by the form.
    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}
