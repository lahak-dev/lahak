use crate::core::admin::module::AdminModule;

pub(crate) struct UserAdmin {}

impl AdminModule for UserAdmin {
    fn get_group_title(&self) -> &'static str {
        "authentication-and-permissions"
    }
    fn get_verbose_name(&self) -> &'static str {
        "User"
    }
    fn get_verbose_name_plural(&self) -> &'static str {
        "Users"
    }
    fn get_model_name(&self) -> &'static str {
        "user"
    }
}

pub(crate) struct GroupAdmin {}

impl AdminModule for GroupAdmin {
    fn get_group_title(&self) -> &'static str {
        "authentication-and-permissions"
    }
    fn get_verbose_name(&self) -> &'static str {
        "Group"
    }
    fn get_verbose_name_plural(&self) -> &'static str {
        "Groups"
    }
    fn get_model_name(&self) -> &'static str {
        "group"
    }
}
