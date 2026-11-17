# CSRF protection

Lahak uses a synchronizer token to protect requests that change application
state. The protection has two parts:

1. `CsrfLayer` creates or reads the CSRF cookie and makes a `CsrfToken`
   available to handlers.
2. `CsrfProtectedForm<T>` extracts a submitted form and verifies its
   `authentication_token` before the handler receives it.

The layer does not automatically reject POST requests. State-changing routes
must use `CsrfProtectedForm` (or explicitly verify a `CsrfToken`) so that the
submitted token is checked. See [Forms](forms.md) for the form model that the
extractor builds on.

## Rendering a token

A GET handler extracts `CsrfToken`, generates the form value, and includes it
in the template. Returning the token together with the template also emits the
CSRF cookie:

```rust,ignore
use axum::response::IntoResponse;
use axum_csrf::CsrfToken;

pub async fn edit_page(token: CsrfToken) -> impl IntoResponse {
    let authentication_token = token.authenticity_token().unwrap();
    let template = EditTemplate { authentication_token };

    (token, template)
}
```

The template must submit the value as a hidden field. Lahak provides a small
Askama macro in `templates/csrf.html` so templates do not need to repeat the
markup:

```html
{% import "csrf.html" as csrf %}

<form method="post">
  {{ csrf::render(authentication_token) }}
  <!-- other fields -->
  <button type="submit">Save</button>
</form>
```

The macro expands to:

```html
<input type="hidden" name="authentication_token" value="...">
```

## Protecting a POST handler

The form type derives `CsrfProtected`, and the route uses
`CsrfProtectedForm<T>` instead of Axum's plain `Form<T>`. See
[Forms](forms.md#handling-a-request) for the decoding behavior and route
lifecycle.

```rust,ignore
use axum::response::IntoResponse;
use lahak::core::extractors::CsrfProtectedForm;
use lahak::CsrfProtected;

#[derive(serde::Deserialize, CsrfProtected)]
struct UpdateForm {
    authentication_token: String,
    name: String,
}

pub async fn update(
    CsrfProtectedForm(form): CsrfProtectedForm<UpdateForm>,
) -> impl IntoResponse {
    // The token has already been verified here.
    save_name(&form.name).await;
    redirect_after_success()
}
```

The derive reads `authentication_token` by default. Use
`#[csrf(field = "field_name")]` when the form uses a different field name.

Invalid or missing tokens are rejected before the handler runs. Invalid tokens
return `403 Forbidden`; malformed form bodies retain Axum's normal form
rejection behavior.

## Built-in forms

The login form, admin create/edit forms, admin delete confirmation, and admin
password-change form all use this mechanism. A form that uses the extractor
derives `CsrfProtected`; the token field is `authentication_token` unless
configured with `#[csrf(field = "...")]`. The login form renders its token with
the same `csrf::render` macro; the derive skips the token field instead of
rendering it as a bound field.

Do not rely on the CSRF cookie's `SameSite` setting alone. Always include and
verify the form token for every state-changing request, including administrative
actions.

## Signing material and multiple instances

The default server derives the CSRF cookie key and form-token salt from
`application.secret_key` using HKDF with distinct labels. This keeps CSRF
tokens valid across instances and restarts when every instance is configured
with the same secret. Without `application.secret_key`, each process generates
its own random material, which is suitable only for a single development
process.

`application.secret_key_fallbacks` contains previous master secrets that are
accepted for verification during rotation. New CSRF cookies and form tokens are
always issued with the current `secret_key`. All instances must share the same
primary key and fallback set. See [Configuration](configuration.md#secret-key-and-rotation)
for the rotation sequence.

The default server marks the CSRF cookie `Secure` and uses the `__Host-` prefix
when `application.production` is enabled, and sets `SameSite=Strict`. Session
cookies use `Secure`, `HttpOnly`, `SameSite=Strict`, and the `__Host-` prefix
in production. The logout action is a CSRF-protected POST; `Clear-Site-Data`
is sent only by that logout response, never on ordinary responses, because it
would clear the session and CSRF cookies on every page load.
