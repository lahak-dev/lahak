use clap::{ArgMatches, Command};

use crate::auth::forms::NewUserForm;
use crate::auth::models::User;
use crate::core::app::CliCommandHandler;
use crate::core::configuration::Settings;
use crate::core::db::{get_db_conn, ConnOpts::WithDB};

pub struct AuthCliHandler;

#[async_trait::async_trait]
impl CliCommandHandler for AuthCliHandler {
    async fn handle_command(&self, command_name: &str, matches: &ArgMatches, settings: &Settings) {
        match command_name {
            "create-user" => {
                let username = matches.get_one::<String>("username").unwrap();
                let email = matches.get_one::<String>("email").unwrap();
                let admin = matches.get_flag("admin");
                let superuser = matches.get_flag("superuser");

                create_user(settings, username, email, admin, superuser).await;
            }
            _ => {
                eprintln!("Unknown command: {}", command_name);
            }
        }
    }
}

pub fn get_auth_commands() -> Vec<Command> {
    vec![Command::new("create-user")
        .about("Create a new user")
        .arg(
            clap::Arg::new("username")
                .short('u')
                .long("username")
                .required(true)
                .help("Username for the new user"),
        )
        .arg(
            clap::Arg::new("email")
                .short('e')
                .long("email")
                .required(true)
                .help("Email address for the new user"),
        )
        .arg(
            clap::Arg::new("admin")
                .long("admin")
                .action(clap::ArgAction::SetTrue)
                .help("User can access admin pages"),
        )
        .arg(
            clap::Arg::new("superuser")
                .long("superuser")
                .action(clap::ArgAction::SetTrue)
                .help("User is granted all permissions"),
        )]
}

async fn create_user(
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
    } else {
        println!("User '{}' created successfully!", username);
    }
}
