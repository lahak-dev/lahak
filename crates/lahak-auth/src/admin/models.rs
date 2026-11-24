use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct UserInAdminList {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
}

/// Minimal user header for the password-change page.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserPasswordHeader {
    pub username: String,
    pub email: String,
    pub is_admin: bool,
    pub is_superuser: bool,
}

/// Full user row loaded for the admin edit form.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserAdminEdit {
    pub id: Uuid,
    pub username: String,
    pub email: String,
    pub first_name: String,
    pub last_name: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
    pub last_login: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct GroupInAdminList {
    pub id: Uuid,
    pub name: String,
}
