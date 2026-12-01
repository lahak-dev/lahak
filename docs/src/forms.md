# Forms

Lahak forms combine three concerns: deserializing submitted fields into a Rust
struct, validating that struct, and turning it back into HTML fields with field
and global errors.

The form abstraction is the `LahakForm` trait. Most forms should derive it
rather than implement the trait by hand.

The model is intentionally close to Django:

- the **form** owns data, validation, and field metadata;
- a **widget** owns presentation and HTML attributes;
- a **bound field** joins one widget with the current value, choices, generated
  ID, and errors for one request.

## A derived form

```rust,ignore
use lahak::core::forms::{FormErrors, PasswordInput, TextInput, Textarea};
use lahak::{CsrfProtected, LahakForm};
use serde::Deserialize;
use validator::Validate;

#[derive(Default, Deserialize, LahakForm, CsrfProtected, Validate)]
pub struct LoginForm {
    pub authentication_token: String,

    #[widget(TextInput::new().attr("autocomplete", "username"), label = "username")]
    #[validate(length(min = 3))]
    pub username: String,

    #[widget(PasswordInput::new(), label = "password")]
    #[validate(length(min = 8, max = 1024))]
    pub password: String,

    #[widget(Textarea::new().rows(4))]
    pub bio: String,

    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}
```

The derive macro generates `fields`, `add_error_to_field`, `errors`, and choice
validation. Fields are included as bound fields by default; use
`#[widget(skip)]` for other internal values. Selection fields use `Choices` and
are skipped automatically when named by `options = "..."`.

Widget selection can be explicit or inferred:

```rust,ignore
pub active: bool,            // CheckboxInput, not required
pub age: u32,                // NumberInput
pub nickname: Option<String>, // TextInput, not required
pub name: String,            // TextInput
```

See [Widgets](forms/widgets.md) for the widget catalog, attributes, custom
widgets, and multiple-choice fields.

## Reserved fields

The derive reserves two field names:

- `_form_errors` holds the validation error map.
- `authentication_token` holds the CSRF token.

Both are excluded from generated fields automatically. The errors field is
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
use lahak::core::extractors::CsrfProtectedForm;
use lahak::core::forms::LahakForm;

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
form's error map, validates any selected choices against their source, and
returns `false` when the map contains errors. Submitted values remain in the
form, so redisplaying it preserves user input. Validate again at a business or
database boundary when appropriate; model code should not assume that every
caller used a particular HTTP route. See
[Validation](forms/validation.md) for the lifecycle and error-map behavior.

The form type must also derive `CsrfProtected`, because the extractor reads its
token field. See [CSRF protection](csrf.md) for the token flow and the
`#[csrf(field = "...")]` override.

The extractor decodes with `axum-extra`'s `Form`, which is backed by
`serde_html_form`. Unlike Axum's plain `Form`, repeated keys such as
`groups=a&groups=b` deserialize into `Vec` fields; scalar forms behave the same
way. See [Widgets](forms/widgets.md#multiple-values-and-choices) for multiple-choice
widgets.

For forms with dynamic choices, populate those choices before validation. In
the admin flow, `AdminForm::prepare` runs before `is_valid`, so choices are
available both for validation and redisplay.

## Rendering a form

Templates iterate over the form's bound fields:

```html
<form method="post" action="{{ "auth:login" | urls::url }}"
      {% if form.is_multipart() %}enctype="multipart/form-data"{% endif %}>
  {% for field in form.fields() %}
    {{ field.render(&meta)|safe }}
  {% endfor %}
  {{ form.render_non_field_errors(&meta)|safe }}
  <button type="submit">{{ "submit" | i18n::t }}</button>
</form>
```

Import `use lahak::core::urls;` in the module that defines the template so the
`url` filter is in scope. See [Named routes and URL reversing](urls.md).

`BoundField::render` delegates to its widget, which renders the control and the
default label/help/error wrapper. The `|safe` filter is intentional: the widget
template has already escaped its interpolated values. Do not use `|safe` on
untrusted strings inserted directly into a template.

See [Widgets](forms/widgets.md) for the rendered controls, labels,
translations, and error display.

## Custom forms

Forms that cannot use the derive macro can implement `LahakForm` manually. The
implementation must provide bound fields, error insertion, and error access:

```rust,ignore
impl LahakForm for SearchForm {
    fn fields(&self) -> Vec<BoundField<'_>> {
        vec![BoundField {
            widget: std::sync::Arc::new(TextInput::new()),
            id: "id_q".to_owned(),
            name: "q".to_owned(),
            label: "search".to_owned(),
            help_text: None,
            value: self.q.clone(),
            checked: false,
            required: false,
            disabled: false,
            readonly: false,
            options: Vec::new(),
            selected_values: Vec::new(),
            errors: self._form_errors.as_ref().and_then(|e| e.get("q")).map(Vec::as_slice),
        }]
    }

    fn add_error_to_field(
        &mut self,
        field: &str,
        error: &validator::ValidationError,
    ) -> Result<(), String> {
        // Initialize self._form_errors and append a converted error.
        todo!()
    }

    fn errors(&self) -> Option<&FormErrors> {
        self._form_errors.as_ref()
    }
}
```

## Further reading

- [Widgets](forms/widgets.md) documents the form/widget/bound-field model, the
  built-in widgets, attributes, custom widgets, and choice fields.
- [Validation](forms/validation.md) covers `validator` rules, the validation
  lifecycle, and translated error messages.
- [CSRF protection](csrf.md) explains how the form token is issued, submitted,
  and verified.
