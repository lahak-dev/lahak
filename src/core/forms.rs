use validator::Validate;

use super::widgets::Widget;

pub trait LahakForm: Validate {
    fn get_widgets(&self) -> Vec<Widget>;
}
