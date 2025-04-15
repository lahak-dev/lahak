use askama::Template;
use axum::http::Uri;
use axum::response::{IntoResponse, Redirect};
use axum::{http::StatusCode, Form};
use axum_csrf::CsrfToken;
use axum_htmx::{HxRedirect, HxRequest};
use lahak_derive::TemplateResponse;
use tracing::instrument;
use validator::ValidationError;

use crate::core::extractors::TemplateMeta;
use crate::core::forms::LahakForm;

use super::{backend::AuthSession, forms::LoginForm};

/// Login page template
#[derive(Template, TemplateResponse)]
#[template(path = "auth/login.html", whitespace = "minimize")]
struct LoginTemplate {
    meta: TemplateMeta,
    form: LoginForm,
}

/// Partial template for the login form, included by LoginTemplate
#[derive(Template, TemplateResponse)]
#[template(path = "auth/login.html", block = "login_form")]
struct LoginFormTemplate {
    meta: TemplateMeta,
    form: LoginForm,
}

/// Logout page template
#[derive(Template, TemplateResponse)]
#[template(path = "auth/logout.html")]
struct LogoutTemplate {
    meta: TemplateMeta,
}

pub async fn login(meta: TemplateMeta, token: CsrfToken) -> impl IntoResponse {
    let form = LoginForm {
        authentication_token: token.authenticity_token().unwrap(),
        ..LoginForm::default()
    };

    let template = LoginTemplate { meta, form };

    (token, template)
}

/// login POST handler (full and htmx boosted)
#[instrument(skip_all, fields(username=creds.username))]
pub async fn do_login(
    meta: TemplateMeta,
    mut auth_session: AuthSession,
    token: CsrfToken,
    HxRequest(hx_request): HxRequest,
    Form(mut creds): Form<LoginForm>,
) -> impl IntoResponse {
    // CSRF token verification
    if token.verify(&creds.authentication_token).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Authenticate
    let auth_res = auth_session.authenticate(creds.clone()).await;
    if auth_res.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    creds.is_valid();
    let user = auth_res.unwrap();
    if user.is_none() {
        // Login failed
        creds
            .add_error_to_field("__global__", &ValidationError::new("login-failed"))
            .unwrap();
        if !hx_request {
            let template = LoginTemplate { meta, form: creds };
            return (StatusCode::UNAUTHORIZED, template).into_response();
        } else {
            let template = LoginFormTemplate { meta, form: creds };
            return template.into_response();
        }
    }
    // Login successful
    let user = user.unwrap();
    if auth_session.login(&user).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if !hx_request {
        return Redirect::to("/").into_response();
    } else {
        return (HxRedirect(Uri::from_static("/")), "").into_response();
    }
}

/// Logout handler
pub async fn logout(mut meta: TemplateMeta, mut auth_session: AuthSession) -> impl IntoResponse {
    match auth_session.logout().await {
        Ok(_) => {
            meta.user = None;
            LogoutTemplate { meta }.into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub fn create_redicrect_for_login() -> Redirect {
    Redirect::temporary("/auth/login")
}
