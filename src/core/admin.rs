use crate::core::configuration::Settings;

pub struct AdminSite<'a> {
    settings: &'a Settings,
}

impl<'a> AdminSite<'a> {
    pub fn new(settings: &'a Settings) -> Self {
        Self { settings }
    }
}

pub trait AdminModel {
    /// The title to display in the admin site. Will be translated with fluent
    fn get_title(&self) -> &'static str;
    /// The model name (will be used in URLs, created permission, etc)
    fn get_model_name(&self) -> &'static str;
    /// The default permissions to create during registration
    fn get_defult_permissions(&self) -> Vec<String> {
        let model_name = self.get_model_name();
        vec![
            format!("{model_name}.add"),
            format!("{model_name}.change"),
            format!("{model_name}.delete"),
            format!("{model_name}.view"),
        ]
    }
    /// The permissions to create during registration. Overrride this for adding your own custom permissions
    fn get_model_permissions(&self) -> Vec<String> {
        self.get_defult_permissions()
    }
}
