use crate::core::admin::AdminModel;

pub(crate) struct UserAdmin {}

impl AdminModel for UserAdmin {
    fn get_group_title(&self) -> &'static str {
        "authentication-and-permissions"
    }
    fn get_title(&self) -> &'static str {
        "users"
    }
    fn get_model_name(&self) -> &'static str {
        "user"
    }
}

pub(crate) struct GroupAdmin {}

impl AdminModel for GroupAdmin {
    fn get_group_title(&self) -> &'static str {
        "authentication-and-permissions"
    }
    fn get_title(&self) -> &'static str {
        "groups"
    }
    fn get_model_name(&self) -> &'static str {
        "group"
    }
}
