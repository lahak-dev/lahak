use crate::core::validation_errors::{validation_errors_as_hashmap, ValidationErrorsMap};
use askama::Template;
use axum::http::Uri;
use axum::response::{IntoResponse, Redirect};
use axum::{http::StatusCode, routing::get, Form, Router};
use axum_csrf::CsrfToken;
use axum_htmx::{HxRedirect, HxRequest};
use tracing::instrument;
use validator::{ValidationError, ValidationErrors};

use crate::core::{extractors::TemplateMeta, state::AppState};

use super::{backend::AuthSession, forms::LoginForm};

/// Login page template
#[derive(Template)]
#[template(path = "auth/login.html")]
struct LoginTemplate<'a> {
    meta: TemplateMeta,
    form: LoginForm,
    errors: Option<ValidationErrorsMap<'a>>,
}

/// Partial template for the login form, included by LoginTemplate
#[derive(Template)]
#[template(path = "auth/_login_form.html")]
struct LoginFormTemplate<'a> {
    meta: TemplateMeta,
    form: LoginForm,
    errors: Option<ValidationErrorsMap<'a>>,
}

/// Logout page template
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

/// login POST handler (full and htmx boosted)
#[instrument(skip_all, fields(username=creds.username))]
pub async fn do_login(
    meta: TemplateMeta,
    mut auth_session: AuthSession,
    token: CsrfToken,
    HxRequest(hx_request): HxRequest,
    Form(creds): Form<LoginForm>,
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
    let user = auth_res.unwrap();
    if user.is_none() {
        // Login failed
        let mut errors = ValidationErrors::new();
        errors.add("__global__", ValidationError::new("login-failed"));
        if !hx_request {
            let template = LoginTemplate {
                meta,
                form: creds,
                errors: Some(validation_errors_as_hashmap(&errors)),
            };
            return (StatusCode::UNAUTHORIZED, template).into_response();
        } else {
            let template = LoginFormTemplate {
                meta,
                form: creds,
                errors: Some(validation_errors_as_hashmap(&errors)),
            };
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

pub fn get_routes() -> Router<AppState> {
    Router::new()
        .route("/login", get(login).post(do_login))
        .route("/logout", get(logout))
}
