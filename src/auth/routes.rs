use crate::core::validation_errors::{validation_errors_as_hashmap, ValidationErrorsMap};
use askama::Template;
use axum::{
    http::StatusCode,
    response::{IntoResponse, Redirect},
    routing::get,
    Form, Router,
};
use axum_csrf::CsrfToken;
use tracing::instrument;
use validator::{ValidationError, ValidationErrors};

use crate::core::{extractors::TemplateMeta, state::AppState};

use super::{backend::AuthSession, forms::LoginForm};

#[derive(Template)]
#[template(path = "auth/login.html")]
struct LoginTemplate<'a> {
    meta: TemplateMeta,
    form: LoginForm,
    errors: Option<ValidationErrorsMap<'a>>,
}

#[derive(Template)]
#[template(path = "auth/logout.html")]
struct LogoutTemplate {
    meta: TemplateMeta,
}

pub async fn login(meta: TemplateMeta, token: CsrfToken) -> impl IntoResponse {
    let form = LoginForm {
        authentication_token: token.authenticity_token().unwrap(),
        ..LoginForm::default()
    };

    let template = LoginTemplate {
        meta,
        form,
        errors: None,
    };

    (token, template)
}

#[instrument(skip_all, fields(username=creds.username))]
pub async fn do_login(
    meta: TemplateMeta,
    mut auth_session: AuthSession,
    token: CsrfToken,
    Form(creds): Form<LoginForm>,
) -> impl IntoResponse {
    if token.verify(&creds.authentication_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let auth_res = auth_session.authenticate(creds.clone()).await;
    if auth_res.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let user = auth_res.unwrap();
    if user.is_none() {
        let mut errors = ValidationErrors::new();
        errors.add("__global__", ValidationError::new("login-failed"));
        let template = LoginTemplate {
            meta,
            form: creds,
            errors: Some(validation_errors_as_hashmap(&errors)),
        };
        return (StatusCode::UNAUTHORIZED, template).into_response();
    }
    let user = user.unwrap();
    if auth_session.login(&user).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    return Redirect::to("/").into_response();
}

pub async fn logout(mut meta: TemplateMeta, mut auth_session: AuthSession) -> impl IntoResponse {
    match auth_session.logout().await {
        Ok(_) => {
            meta.user = None;
            LogoutTemplate { meta }.into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub fn get_routes() -> Router<AppState> {
    Router::new()
        .route("/login", get(login).post(do_login))
        .route("/logout", get(logout))
}
