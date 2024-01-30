use askama::Template;
use axum::{response::IntoResponse, routing::get, Router};

use crate::core::{extractors::TemplateMeta, state::AppState};

use super::forms::LoginForm;

#[derive(Template)]
#[template(path = "auth/login.html")]
struct LoginTemplate {
    meta: TemplateMeta,
    form: LoginForm,
}

pub async fn login(meta: TemplateMeta) -> impl IntoResponse {
    LoginTemplate {
        meta,
        form: LoginForm::default(),
    }
}

pub fn get_routes() -> Router<AppState> {
    Router::new().route("/login", get(login))
}
