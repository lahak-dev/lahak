use crate::auth::forms::NewUserForm;
use crate::auth::models::User;
use crate::core::configuration::Settings;
use crate::core::db::{get_db_conn, ConnOpts::WithDB};

pub async fn create_user(
    settings: &Settings,
    username: &str,
    email: &str,
    admin: bool,
    superuser: bool,
) {
    let password = rpassword::prompt_password("Password: ").unwrap();
    let password_again = rpassword::prompt_password("Password again: ").unwrap();

    let new_user = NewUserForm::new(
        username,
        email,
        &password,
        &password_again,
        admin,
        superuser,
    );

    let conn = get_db_conn(&settings.database, WithDB).await;
    let res = User::create_from_form(&conn, &new_user).await;

    if let Err(e) = res {
        eprintln!("Error creating user: {}", e);
    }
}
