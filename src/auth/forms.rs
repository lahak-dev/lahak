use lahak_derive::LahakForm;
use serde::Deserialize;
use std::collections::HashMap;
use validator::Validate;

use crate::core::forms::LahakForm as LahakFormTrait;
use crate::core::forms::{CsrfProtected, FormErrors};
use crate::core::widgets::{InputType, Widget};

fn deserialize_form_fields<'de, D>(
    deserializer: D,
) -> Result<HashMap<String, Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct FieldsVisitor;
    impl<'de> serde::de::Visitor<'de> for FieldsVisitor {
        type Value = HashMap<String, Vec<String>>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("form fields")
        }

        fn visit_map<M>(self, mut map: M) -> Result<Self::Value, M::Error>
        where
            M: serde::de::MapAccess<'de>,
        {
            let mut fields = HashMap::new();
            while let Some((key, value)) = map.next_entry::<String, String>()? {
                fields.entry(key).or_insert_with(Vec::new).push(value);
            }
            Ok(fields)
        }
    }
    deserializer.deserialize_map(FieldsVisitor)
}

fn field(fields: &HashMap<String, Vec<String>>, name: &str) -> String {
    fields
        .get(name)
        .and_then(|values| values.first())
        .cloned()
        .unwrap_or_default()
}

fn bool_field(fields: &HashMap<String, Vec<String>>, name: &str) -> bool {
    field(fields, name) == "true"
}

macro_rules! impl_user_deserialize {
    ($form:ty, $is_new:literal) => {
        impl<'de> Deserialize<'de> for $form {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                let fields = deserialize_form_fields(deserializer)?;
                Ok(Self {
                    username: field(&fields, "username"),
                    email: field(&fields, "email"),
                    password: if $is_new {
                        field(&fields, "password")
                    } else {
                        String::new()
                    },
                    password_again: if $is_new {
                        field(&fields, "password_again")
                    } else {
                        String::new()
                    },
                    is_admin: bool_field(&fields, "is_admin"),
                    is_superuser: bool_field(&fields, "is_superuser"),
                    is_active: bool_field(&fields, "is_active"),
                    groups: fields.get("groups").cloned().unwrap_or_default(),
                    authentication_token: field(&fields, "authentication_token"),
                    group_options: Vec::new(),
                    errors: None,
                })
            }
        }
    };
}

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
#[derive(Default, Debug, Validate)]
pub struct AdminUserFormNew {
    pub authentication_token: String,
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
    pub is_active: bool,
    pub groups: Vec<String>,
    pub group_options: Vec<(String, String)>,
    pub errors: Option<FormErrors>,
}

/// Admin form for editding an existing user
#[derive(Default, Debug, Validate)]
pub struct AdminUserFormEdit {
    pub authentication_token: String,
    #[validate(length(min = 3, max = 250))]
    pub username: String,
    #[validate(email)]
    pub email: String,
    pub password: String,
    pub password_again: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
    pub groups: Vec<String>,
    pub group_options: Vec<(String, String)>,
    pub errors: Option<FormErrors>,
}

impl_user_deserialize!(AdminUserFormNew, true);
impl_user_deserialize!(AdminUserFormEdit, false);

macro_rules! impl_user_form {
    ($form:ty) => {
        impl LahakFormTrait for $form {
            fn get_widgets(&self) -> Vec<Widget<'_>> {
                vec![
                    Widget {
                        input_type: InputType::Global,
                        name: "__global__".into(),
                        errors: self.errors.as_ref().and_then(|e| e.get("__global__")),
                        ..Widget::default()
                    },
                    Widget {
                        id: "id_username".into(),
                        name: "username".into(),
                        label: "username".into(),
                        value: self.username.clone(),
                        errors: self.errors.as_ref().and_then(|e| e.get("username")),
                        ..Widget::default()
                    },
                    Widget {
                        id: "id_email".into(),
                        name: "email".into(),
                        label: "email".into(),
                        value: self.email.clone(),
                        errors: self.errors.as_ref().and_then(|e| e.get("email")),
                        ..Widget::default()
                    },
                    Widget {
                        input_type: InputType::Password,
                        id: "id_password".into(),
                        name: "password".into(),
                        label: "password".into(),
                        value: self.password.clone(),
                        errors: self.errors.as_ref().and_then(|e| e.get("password")),
                        ..Widget::default()
                    },
                    Widget {
                        input_type: InputType::Password,
                        id: "id_password_again".into(),
                        name: "password_again".into(),
                        label: "password-again".into(),
                        value: self.password_again.clone(),
                        errors: self.errors.as_ref().and_then(|e| e.get("password_again")),
                        ..Widget::default()
                    },
                    Widget {
                        input_type: InputType::Checkbox,
                        name: "is_admin".into(),
                        label: "is-admin".into(),
                        value: self.is_admin.to_string(),
                        errors: self.errors.as_ref().and_then(|e| e.get("is_admin")),
                        ..Widget::default()
                    },
                    Widget {
                        input_type: InputType::Checkbox,
                        name: "is_superuser".into(),
                        label: "is-superuser".into(),
                        value: self.is_superuser.to_string(),
                        errors: self.errors.as_ref().and_then(|e| e.get("is_superuser")),
                        ..Widget::default()
                    },
                    Widget {
                        input_type: InputType::CheckboxMultiple,
                        id: "id_groups".into(),
                        name: "groups".into(),
                        label: "Groups".into(),
                        options: self.group_options.clone(),
                        selected_values: self.groups.clone(),
                        errors: self.errors.as_ref().and_then(|e| e.get("groups")),
                        ..Widget::default()
                    },
                ]
            }
            fn add_error_to_field(
                &mut self,
                field: &str,
                error: &validator::ValidationError,
            ) -> Result<(), String> {
                if self.errors.is_none() {
                    self.errors = Some(std::collections::HashMap::new());
                }
                let errors = self.errors.as_mut().unwrap();
                errors
                    .entry(field.to_owned())
                    .or_default()
                    .push(crate::core::forms::convert_error_to_fluent(error));
                Ok(())
            }
            fn get_errors(&self) -> Option<&FormErrors> {
                self.errors.as_ref()
            }
        }
    };
}

impl_user_form!(AdminUserFormNew);
impl_user_form!(AdminUserFormEdit);

impl CsrfProtected for AdminUserFormNew {
    fn authentication_token(&self) -> &str {
        &self.authentication_token
    }
}

impl CsrfProtected for LoginForm {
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
    fn admin_edit_form_decodes_multiple_groups() {
        let result = serde_urlencoded::from_str::<AdminUserFormEdit>(
            "username=alice&email=alice%40example.com&groups=a&groups=b",
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn password_form_requires_matching_passwords() {
        let mut form: AdminUserPasswordForm =
            serde_urlencoded::from_str("password=secret&password_again=different").unwrap();

        assert!(!form.is_valid());
        assert!(form.has_errors());
    }
}
