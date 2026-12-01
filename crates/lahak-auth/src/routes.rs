use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use askama::Template;
use axum::extract::{ConnectInfo, Query, State};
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
use lahak_core::mail::EmailMessage;
use lahak_core::state::AppState;
use lahak_core::urls::{self, UrlArgs, UrlRegistry};

use super::{
    forms::{LoginForm, PasswordResetForm, PasswordResetRequestForm},
    models::User,
    password_reset::{PasswordResetToken, PASSWORD_RESET_TTL},
    rate_limit::{login_attempt_key, LoginRateLimiter},
    session::AuthSession,
};

/// Login page template
#[derive(Template, TemplateResponse)]
#[template(path = "auth/login.html", whitespace = "minimize")]
struct LoginTemplate {
    meta: TemplateMeta,
    form: LoginForm,
    logged_out: bool,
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

/// Password reset request page template.
#[derive(Template, TemplateResponse)]
#[template(path = "auth/password_reset.html", whitespace = "minimize")]
struct PasswordResetTemplate {
    meta: TemplateMeta,
    form: PasswordResetRequestForm,
}

/// Confirmation page shown after a reset request is accepted.
#[derive(Template, TemplateResponse)]
#[template(path = "auth/password_reset_sent.html")]
struct PasswordResetSentTemplate {
    meta: TemplateMeta,
}

/// New password form shown when a reset token is valid.
#[derive(Template, TemplateResponse)]
#[template(path = "auth/password_reset_confirm.html")]
struct PasswordResetConfirmTemplate {
    meta: TemplateMeta,
    form: PasswordResetForm,
}

/// Page shown for a missing, expired, or already-used reset token.
#[derive(Template, TemplateResponse)]
#[template(path = "auth/password_reset_invalid.html")]
struct PasswordResetInvalidTemplate {
    meta: TemplateMeta,
}

/// Page shown after the password has been changed.
#[derive(Template, TemplateResponse)]
#[template(path = "auth/password_reset_complete.html")]
struct PasswordResetCompleteTemplate {
    meta: TemplateMeta,
}

#[derive(Debug, Deserialize)]
/// Query parameters for the password reset confirmation page.
pub struct PasswordResetConfirmQuery {
    /// Single-use reset token.
    #[serde(default)]
    pub token: String,
}

/// Query parameters for the login page.
#[derive(Debug, Deserialize)]
pub struct LoginQuery {
    /// URL to return to after a successful login.
    #[serde(default)]
    pub next: Option<String>,
    /// Whether to show the logged-out notice.
    #[serde(default)]
    pub logged_out: bool,
}

/// Render the login page.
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

    let template = LoginTemplate {
        meta,
        form,
        logged_out: query.logged_out,
    };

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
            let template = LoginTemplate {
                meta,
                form: creds,
                logged_out: false,
            };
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
                let template = LoginTemplate {
                    meta,
                    form: creds,
                    logged_out: false,
                };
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
    meta: TemplateMeta,
    mut auth_session: AuthSession,
    CsrfProtectedForm(_form): CsrfProtectedForm<CsrfForm>,
) -> Response {
    match auth_session.logout().await {
        Ok(_) => {
            let login_url = meta
                .urls
                .reverse_with_query(
                    "auth:login",
                    UrlArgs::new(),
                    UrlArgs::new().insert("logged_out", "true"),
                )
                .expect("auth login route must be registered");
            let mut response = Redirect::to(login_url.as_str()).into_response();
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

/// Render the password reset request form.
pub async fn password_reset(meta: TemplateMeta, token: CsrfToken) -> impl IntoResponse {
    let form = PasswordResetRequestForm {
        authentication_token: token.authenticity_token().unwrap(),
        ..PasswordResetRequestForm::default()
    };

    (token, PasswordResetTemplate { meta, form })
}

/// Accept a password reset request.
///
/// The response is intentionally the same whether or not the email belongs to
/// an account, so the endpoint cannot be used to enumerate users.
pub async fn do_password_reset(
    State(state): State<AppState>,
    meta: TemplateMeta,
    Extension(limiter): Extension<Arc<LoginRateLimiter>>,
    connect_info: Option<Extension<ConnectInfo<SocketAddr>>>,
    CsrfProtectedForm(mut form): CsrfProtectedForm<PasswordResetRequestForm>,
) -> Response {
    if !form.is_valid() {
        return (
            StatusCode::BAD_REQUEST,
            PasswordResetTemplate { meta, form },
        )
            .into_response();
    }

    let email = form.email.trim();
    let client_ip = connect_info.map(|Extension(ConnectInfo(address))| address.ip());
    let limit_key = login_attempt_key(email, client_ip);
    if let Err(retry_after) = limiter.check(&limit_key) {
        tracing::warn!(
            target: "lahak::audit",
            action = "auth.password_reset.rate_limited",
            outcome = "denied",
            "password reset rate limited"
        );
        return rate_limited(retry_after);
    }

    match User::find_active_by_email(&state.db_pool, email).await {
        Ok(Some(user)) => send_password_reset_email(&state, &meta, &user).await,
        Ok(None) => {}
        Err(error) => {
            tracing::error!(%error, "failed to look up user for password reset");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }

    PasswordResetSentTemplate { meta }.into_response()
}

async fn send_password_reset_email(state: &AppState, meta: &TemplateMeta, user: &User) {
    let token = match PasswordResetToken::issue(&state.db_pool, user.id).await {
        Ok(token) => token,
        Err(error) => {
            tracing::error!(%error, user_id = %user.id, "failed to issue password reset token");
            return;
        }
    };

    let path = match state.urls.reverse_with_query(
        "auth:password_reset_confirm",
        UrlArgs::new(),
        UrlArgs::new().insert("token", token.as_str()),
    ) {
        Ok(path) => path,
        Err(error) => {
            tracing::error!(%error, "failed to reverse password reset route");
            return;
        }
    };
    let reset_url = format!(
        "{}{}",
        state.settings.application.base_url.trim_end_matches('/'),
        path.as_str()
    );

    let subject = meta.fluent("password-reset-email-subject");
    let intro = meta.fluent_with_args(
        "password-reset-email-intro",
        lahak_core::i18n_args!("username" => user.username.clone()),
    );
    let instructions = meta.fluent("password-reset-email-instructions");
    let expiry = meta.fluent_with_args(
        "password-reset-email-expiry",
        lahak_core::i18n_args!("hours" => PASSWORD_RESET_TTL.as_secs() / 3600),
    );
    // Fluent wraps placeables in invisible Unicode bidi isolation marks. Keep
    // the URL out of the translated string and strip marks from the
    // surrounding text so copied links stay clean.
    let body = format!(
        "{}\n\n{}\n\n{}\n\n{}",
        strip_bidi_isolates(intro),
        instructions,
        reset_url,
        strip_bidi_isolates(expiry)
    );

    let message = match EmailMessage::builder()
        .to(user.email.as_str())
        .subject(subject)
        .text(body)
        .build()
    {
        Ok(message) => message,
        Err(error) => {
            tracing::error!(%error, user_id = %user.id, "failed to compose password reset email");
            return;
        }
    };

    if let Err(error) = state.mailers.default().send(message).await {
        tracing::error!(%error, user_id = %user.id, "failed to send password reset email");
    }
}

fn strip_bidi_isolates(text: String) -> String {
    text.chars()
        .filter(|character| !matches!(character, '\u{2066}'..='\u{2069}'))
        .collect()
}

/// Render the new password form for a valid reset token.
pub async fn password_reset_confirm(
    State(state): State<AppState>,
    meta: TemplateMeta,
    token: CsrfToken,
    Query(query): Query<PasswordResetConfirmQuery>,
) -> Response {
    match PasswordResetToken::find_valid_user(&state.db_pool, &query.token).await {
        Ok(Some(_)) => {
            let form = PasswordResetForm {
                authentication_token: token.authenticity_token().unwrap(),
                token: query.token,
                ..PasswordResetForm::default()
            };
            (token, PasswordResetConfirmTemplate { meta, form }).into_response()
        }
        Ok(None) => (
            StatusCode::BAD_REQUEST,
            PasswordResetInvalidTemplate { meta },
        )
            .into_response(),
        Err(error) => {
            tracing::error!(%error, "failed to validate password reset token");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// Set a new password using a valid reset token.
pub async fn do_password_reset_confirm(
    State(state): State<AppState>,
    meta: TemplateMeta,
    CsrfProtectedForm(mut form): CsrfProtectedForm<PasswordResetForm>,
) -> Response {
    if !form.is_valid() {
        return (
            StatusCode::BAD_REQUEST,
            PasswordResetConfirmTemplate { meta, form },
        )
            .into_response();
    }

    match PasswordResetToken::redeem(&state.db_pool, &form.token, &form.password).await {
        Ok(Some(user_id)) => {
            tracing::info!(
                target: "lahak::audit",
                action = "auth.password_reset.completed",
                outcome = "success",
                user_id = %user_id,
                "password reset completed"
            );
            PasswordResetCompleteTemplate { meta }.into_response()
        }
        Ok(None) => (
            StatusCode::BAD_REQUEST,
            PasswordResetInvalidTemplate { meta },
        )
            .into_response(),
        Err(error) => {
            tracing::error!(%error, "failed to redeem password reset token");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// Redirect to the login page.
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
