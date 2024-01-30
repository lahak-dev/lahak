use deadpool_postgres::{GenericClient, Pool};
use djangohashers::make_password;
use tokio_postgres::error::SqlState;
use uuid::Uuid;
use validator::Validate;

use super::{errors::CreateUserError, forms::NewUserForm};

pub struct User {}

impl User {
    /// Validate and saves the user in the db.
    pub async fn create(pool: &Pool, create_form: &NewUserForm) -> Result<(), CreateUserError> {
        create_form.validate()?;
        let uid = Uuid::new_v4();
        let client = pool.get().await?;

        client.execute(
            r#"INSERT INTO users (id, username, email, password_hash, is_admin, is_superuser, is_active)
            VALUES ($1, $2, $3, $4, $5, $6, true)"#,
            &[&uid,
            &create_form.username,
            &create_form.email,
            &make_password(&create_form.password),
            &create_form.is_admin,
            &create_form.is_superuser]
        )
        .await
        .map_err(|e| {
            if e.code() == Some(&SqlState::UNIQUE_VIOLATION) {
                return CreateUserError::AlreadyExists;
            }
            e.into()
        })?;

        Ok(())
    }
}
