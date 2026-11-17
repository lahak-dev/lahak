use askama::Template;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum_csrf::CsrfToken;
use axum_htmx::{HxRedirect, HxRequest};
use lahak_derive::TemplateResponse;
use tracing::instrument;
use validator::ValidationError;

use lahak_core::extractors::CsrfProtectedForm;
use lahak_core::extractors::TemplateMeta;
use lahak_core::forms::LahakForm;
use lahak_core::i18n;

use super::{forms::LoginForm, session::AuthSession};

/// Login page template
#[derive(Template, TemplateResponse)]
#[template(path = "auth/login.html", whitespace = "minimize")]
struct LoginTemplate {
    meta: TemplateMeta,
    form: LoginForm,
}

/// Partial template for the login form, included by LoginTemplate
#[derive(Template, TemplateResponse)]
#[template(path = "auth/login_form.html")]
#[allow(dead_code)]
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
    HxRequest(hx_request): HxRequest,
    CsrfProtectedForm(mut creds): CsrfProtectedForm<LoginForm>,
) -> impl IntoResponse {
    if !creds.is_valid() {
        if !hx_request {
            let template = LoginTemplate { meta, form: creds };
            return (StatusCode::BAD_REQUEST, template).into_response();
        }
        let template = LoginFormTemplate { meta, form: creds };
        return (StatusCode::BAD_REQUEST, template).into_response();
    }

    // Authenticate
    let auth_result = auth_session.authenticate(creds.clone()).await;
    let user = match auth_result {
        Ok(Some(user)) => user,
        Ok(None) => {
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
        Err(error) => {
            tracing::error!(%error, "authentication backend failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    // Login successful
    if let Err(error) = auth_session.login(&user).await {
        tracing::error!(%error, "failed to persist login session");
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if !hx_request {
        return Redirect::to("/").into_response();
    } else {
        return (HxRedirect("/".to_string()), "").into_response();
    }
}

/// Logout handler
pub async fn logout(mut meta: TemplateMeta, mut auth_session: AuthSession) -> Response {
    match auth_session.logout().await {
        Ok(_) => {
            meta.user = None;
            let mut response = LogoutTemplate { meta }.into_response();
            response.headers_mut().insert(
                axum::http::header::HeaderName::from_static(
                    lahak_core::http::owasp_headers::CLEAR_SITE_DATA,
                ),
                axum::http::HeaderValue::from_static(
                    lahak_core::http::owasp_headers::CLEAR_SITE_DATA_DEFAULT,
                ),
            );
            response
        }
        Err(error) => {
            tracing::error!(%error, "failed to log out");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub fn create_redirect_for_login() -> Redirect {
    Redirect::temporary("/auth/login")
}
