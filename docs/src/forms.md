# Forms

Lahak forms combine three concerns: deserializing submitted fields into a Rust
struct, validating that struct, and turning it back into HTML widgets with
field and global errors.

The form abstraction is the `LahakForm` trait. Most forms should derive it
rather than implement the trait by hand.

## A derived form

```rust,ignore
use lahak_derive::{CsrfProtected, LahakForm};
use serde::Deserialize;
use validator::Validate;

use lahak_core::forms::FormErrors;

#[derive(Default, Deserialize, LahakForm, CsrfProtected, Validate)]
pub struct LoginForm {
    pub authentication_token: String,

    #[widget(required = true, label = "username")]
    #[validate(length(min = 3))]
    pub username: String,

    #[widget(input_type = "password", label = "password")]
    #[validate(length(min = 4))]
    pub password: String,

    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}
```

The derive macro generates `get_widgets`, `add_error_to_field`, and
`get_errors`. It also adds a global-error widget first. Fields are included as
widgets by default; use `#[widget(skip)]` for other internal values. Choices
for a multiple-choice widget use `WidgetChoices` and are skipped automatically.

See [Widgets](forms/widgets.md) for the `Widget` model, input types, and
multiple-choice fields. See [Validation](forms/validation.md) for the rules
applied by `#[validate]`.

## Reserved fields

The derive reserves two field names:

- `_form_errors` holds the validation error map.
- `authentication_token` holds the CSRF token.

Both are excluded from generated widgets automatically. The errors field is
required; the CSRF field is optional for forms that are not submitted through
`CsrfProtectedForm`.

The error map uses a field name as its key. The special key `__global__` is used
for errors that do not belong to one field, such as an invalid login.

The default names can be changed when a form needs them:

```rust,ignore
#[lahak_form(errors = "form_errors")]
#[csrf(field = "token")]
```

A legitimate field named `errors` is not reserved; the derive still requires
the `_form_errors` field unless you configure another errors field.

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

`is_valid` runs `Validate::validate`, copies every validation error into the
form's error map, and returns `false` when the map contains errors. Submitted
values remain in the form, so redisplaying it preserves user input. Validate
again at a business or database boundary when appropriate; model code should
not assume that every caller used a particular HTTP route. See
[Validation](forms/validation.md) for the lifecycle and error-map behavior.

The form type must also derive `CsrfProtected`, because the extractor reads its
token field. See [CSRF protection](csrf.md) for the token flow and the
`#[csrf(field = "...")]` override.

The extractor decodes with `axum-extra`'s `Form`, which is backed by
`serde_html_form`. Unlike Axum's plain `Form`, repeated keys such as
`groups=a&groups=b` deserialize into `Vec` fields; scalar forms behave the same
way. See [Widgets](forms/widgets.md#multiple-values) for multiple-choice
widgets.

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

See [Widgets](forms/widgets.md) for the rendered controls, labels,
translations, and error display.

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
        // Initialize self._form_errors and append a converted error.
        todo!()
    }

    fn get_errors(&self) -> Option<&FormErrors> {
        self._form_errors.as_ref()
    }
}
```

## Further reading

- [Widgets](forms/widgets.md) documents the `Widget` data model, built-in
  input types, labels, and multiple-choice controls.
- [Validation](forms/validation.md) covers `validator` rules, the validation
  lifecycle, and translated error messages.
- [CSRF protection](csrf.md) explains how the form token is issued, submitted,
  and verified.
