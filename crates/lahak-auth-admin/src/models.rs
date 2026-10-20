use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct UserInAdminList {
    pub id: Uuid,
    pub email: String,
    pub username: String,
    pub is_admin: bool,
    pub is_superuser: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct GroupInAdminList {
    pub id: Uuid,
    pub name: String,
}
