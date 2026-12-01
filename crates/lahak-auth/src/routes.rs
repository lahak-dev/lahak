use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use askama::Template;
use axum::extract::{ConnectInfo, Query};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Extension;
use axum_csrf::CsrfToken;
use axum_htmx::{HxRedirect, HxRequest};
use lahak_derive::TemplateResponse;
use serde::Deserialize;
use tracing::instrument;
use validator::ValidationError;

use lahak_core::extractors::CsrfProtectedForm;
use lahak_core::extractors::TemplateMeta;
use lahak_core::forms::{CsrfForm, LahakForm};
use lahak_core::http::redirect::local_redirect_path;
use lahak_core::i18n;
use lahak_core::urls::{self, UrlArgs, UrlRegistry};

use super::{
    forms::LoginForm,
    rate_limit::{login_attempt_key, LoginRateLimiter},
    session::AuthSession,
};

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

/// Logout confirmation page template
#[derive(Template, TemplateResponse)]
#[template(path = "auth/logout_confirm.html")]
struct LogoutConfirmTemplate {
    meta: TemplateMeta,
    authentication_token: String,
}

/// Logout success page template
#[derive(Template, TemplateResponse)]
#[template(path = "auth/logout.html")]
struct LogoutTemplate {
    meta: TemplateMeta,
}

#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    #[serde(default)]
    pub next: Option<String>,
}

pub async fn login(
    meta: TemplateMeta,
    token: CsrfToken,
    Query(query): Query<LoginQuery>,
) -> Response {
    let next = query.next.as_deref().and_then(local_redirect_path);
    if query.next.is_some() && next.is_none() {
        let login_url = meta
            .urls
            .reverse("auth:login", UrlArgs::new())
            .expect("auth login route must be registered");
        return Redirect::to(login_url.as_str()).into_response();
    }

    let form = LoginForm {
        authentication_token: token.authenticity_token().unwrap(),
        next: next.unwrap_or_default(),
        ..LoginForm::default()
    };

    let template = LoginTemplate { meta, form };

    (token, template).into_response()
}

/// login POST handler (full and htmx boosted)
#[instrument(skip_all, fields(username=creds.username))]
pub async fn do_login(
    meta: TemplateMeta,
    mut auth_session: AuthSession,
    HxRequest(hx_request): HxRequest,
    Extension(limiter): Extension<Arc<LoginRateLimiter>>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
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

    let client_ip = connect_info.map(|Extension(ConnectInfo(address))| address.ip());
    let limit_key = login_attempt_key(&creds.username, client_ip);
    if let Err(retry_after) = limiter.check(&limit_key) {
        tracing::warn!(
            target: "lahak::audit",
            action = "auth.login.rate_limited",
            outcome = "denied",
            "login rate limited"
        );
        return rate_limited(retry_after);
    }

    // Authenticate
    let auth_result = auth_session.authenticate(creds.clone()).await;
    let user = match auth_result {
        Ok(Some(user)) => user,
        Ok(None) => {
            limiter.record_failure(&limit_key);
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
    limiter.record_success(&limit_key);
    let target = local_redirect_path(&creds.next).unwrap_or_else(|| "/".to_owned());
    if !hx_request {
        return Redirect::to(&target).into_response();
    } else {
        return (HxRedirect(target), "").into_response();
    }
}

fn rate_limited(retry_after: Duration) -> Response {
    let seconds = retry_after
        .as_secs()
        .saturating_add(u64::from(retry_after.subsec_nanos() > 0))
        .max(1);
    let mut response = (StatusCode::TOO_MANY_REQUESTS, "Too many login attempts").into_response();
    if let Ok(value) = HeaderValue::from_str(&seconds.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

/// Render the logout confirmation form.
pub async fn logout_confirm(meta: TemplateMeta, token: CsrfToken) -> impl IntoResponse {
    let template = LogoutConfirmTemplate {
        meta,
        authentication_token: token.authenticity_token().unwrap(),
    };
    (token, template)
}

/// Log out after a CSRF-protected confirmation.
pub async fn do_logout(
    mut meta: TemplateMeta,
    mut auth_session: AuthSession,
    CsrfProtectedForm(_form): CsrfProtectedForm<CsrfForm>,
) -> Response {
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

pub fn create_redirect_for_login(urls: &UrlRegistry) -> Redirect {
    let login_url = urls
        .reverse("auth:login", UrlArgs::new())
        .expect("auth login route must be registered");
    Redirect::temporary(login_url.as_str())
}

/// Redirect to the login page and return to `next` after a successful login.
///
/// Unsafe external targets are ignored and the visitor lands on `/` after
/// logging in.
pub fn create_redirect_for_login_to(urls: &UrlRegistry, next: &str) -> Redirect {
    match local_redirect_path(next) {
        Some(next) => {
            let login_url = urls
                .reverse_with_query(
                    "auth:login",
                    UrlArgs::new(),
                    UrlArgs::new().insert("next", next),
                )
                .expect("auth login route must be registered");
            Redirect::temporary(login_url.as_str())
        }
        None => create_redirect_for_login(urls),
    }
}
