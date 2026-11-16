# Forms

Lahak forms combine three concerns: deserializing submitted fields into a Rust
struct, validating that struct, and turning it back into HTML widgets with
field and global errors.

The form abstraction is the `LahakForm` trait. Most forms should derive it
rather than implement the trait by hand.

## A derived form

The derive macro requires a named `errors` field. It is not submitted by the
browser, so it must be skipped during deserialization and widget generation:

```rust,ignore
use lahak_derive::LahakForm;
use serde::Deserialize;
use validator::Validate;

use crate::core::forms::FormErrors;

#[derive(Default, Deserialize, LahakForm, Validate)]
pub struct LoginForm {
    #[widget(input_type = "hidden")]
    pub authentication_token: String,

    #[widget(required = true, label = "username")]
    #[validate(length(min = 3))]
    pub username: String,

    #[widget(input_type = "password", label = "password")]
    #[validate(length(min = 4))]
    pub password: String,

    #[widget(skip)]
    #[serde(skip)]
    pub errors: Option<FormErrors>,
}
```

The `errors` map uses a field name as its key. The special key `__global__` is
used for errors that do not belong to one field, such as an invalid login.

The derive macro generates `get_widgets`, `add_error_to_field`, and
`get_errors`. It also adds a global-error widget first. Fields are included as
widgets by default; use `#[widget(skip)]` for internal values or values that
are rendered separately.

## Handling a request

Use `CsrfProtectedForm<T>` in a route. It decodes the submitted body and
verifies the CSRF token before the handler runs. Validate the submitted form,
redisplay it when invalid, and only perform the operation after validation
succeeds:

```rust,ignore
use axum::response::IntoResponse;
use lahak_core::extractors::CsrfProtectedForm;
use lahak_core::forms::LahakForm;

pub async fn submit(
    CsrfProtectedForm(mut form): CsrfProtectedForm<LoginForm>,
) -> impl IntoResponse {
    if !form.is_valid() {
        return render_form(form).into_response();
    }

    // Authenticate or save the already validated values here.
    redirect_after_success().into_response()
}
```

The form type must also implement `CsrfProtected`; see
[CSRF protection](csrf.md) for the token flow. The extractor decodes with
`axum-extra`'s `Form`, which is backed by `serde_html_form`. Unlike Axum's
plain `Form`, repeated keys such as `groups=a&groups=b` deserialize into `Vec`
fields; scalar forms behave the same way.

`is_valid` runs `Validate::validate`, copies every validation error into the
form's error map, and returns `false` when the map contains errors. Submitted
values remain in the form, so redisplaying it preserves user input. Validate
again at a business or database boundary when appropriate; model code should
not assume that every caller used a particular HTTP route.

## Rendering a form

Templates normally iterate over generated widgets. `Widget::render` selects
the matching Askama partial and returns HTML:

```html
<form method="post" action="/auth/login">
  {% for widget in form.get_widgets() %}
    {{ widget.render(&meta)|safe }}
  {% endfor %}
  <button type="submit">{{ "submit" | i18n::t }}</button>
</form>
```

The `|safe` filter is intentional: `Widget::render` has already rendered and
escaped the widget through Askama. Do not use `|safe` on untrusted strings
inserted directly into a template.

## Custom forms

Forms that cannot use the derive macro can implement `LahakForm` manually. The
implementation must provide widgets, error insertion, and error access:

```rust,ignore
impl LahakForm for SearchForm {
    fn get_widgets(&self) -> Vec<Widget<'_>> {
        vec![/* construct Widget values */]
    }

    fn add_error_to_field(
        &mut self,
        field: &str,
        error: &validator::ValidationError,
    ) -> Result<(), String> {
        // Initialize self.errors and append a converted error.
        todo!()
    }

    fn get_errors(&self) -> Option<&FormErrors> {
        self.errors.as_ref()
    }
}
```

For widget fields and rendering rules, see [Widgets](widgets.md). For
validation attributes and translated messages, see [Validation](validation.md).
