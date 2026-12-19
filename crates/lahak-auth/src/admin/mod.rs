mod access;
/// Admin forms for users and groups.
pub mod forms;
mod history;
mod models;
pub(crate) mod modules;
mod mount;
mod noindex;

pub use access::{admin_guard, can_connect_to_admin, AuthAdminAuthorizer};
pub use history::DbAdminHistory;
pub use mount::{mount_admin, mount_admin_with, mount_admin_with_history};
pub use noindex::{add_admin_noindex, apply_admin_noindex_headers, ADMIN_ROBOTS_TAG};
