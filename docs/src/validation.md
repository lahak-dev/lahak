# Validation

Lahak uses the [`validator`](https://docs.rs/validator) crate. Put
`#[derive(Validate)]` on a form and add `#[validate(...)]` attributes to its
fields. Lahak's `LahakForm::is_valid` adapts the resulting `ValidationErrors`
into the form's `FormErrors` map so widgets can display them.

## Common rules

```rust,ignore
#[derive(Default, Deserialize, LahakForm, Validate)]
pub struct RegistrationForm {
    #[validate(length(min = 3, max = 250))]
    pub username: String,

    #[validate(email)]
    pub email: String,

    #[validate(length(min = 4))]
    pub password: String,

    #[validate(must_match(other = "password"), length(min = 4))]
    pub password_again: String,

    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}
```

The exact rules available are provided by the installed `validator` version.
Common rules include `length`, `email`, `url`, `range`, `regex`, `must_match`,
`contains`, and custom validation functions. Validation is server-side and
must not be replaced by HTML attributes or client-side checks.

The errors field is named `_form_errors` by default. Rename it with
`#[lahak_form(errors = "field_name")]` when necessary.

## The validation lifecycle

1. Axum deserializes the request into the form.
2. The route calls `form.is_valid()`.
3. `Validate::validate` returns field errors, if any.
4. Each error is converted and stored under its field name.
5. The route redisplays the same form when invalid.
6. Widgets read their field's errors while rendering.

`is_valid` does not silently clear existing errors. Create a fresh form for a
fresh validation pass, or clear/replace the error map before deliberately
revalidating. A form with an existing non-empty error map is considered
invalid.

## Adding a global error

Errors unrelated to one field belong under `__global__`. This is useful for
authentication failures or cross-field failures that are not represented by a
single `#[validate]` attribute:

```rust,ignore
use validator::ValidationError;
use crate::core::forms::LahakForm;

form.add_error_to_field(
    "__global__",
    &ValidationError::new("login-failed"),
)?;
```

The derived implementation initializes `_form_errors` when necessary and
converts the error before storing it. `has_errors()` reports whether any field
or global errors exist.

## Error codes and Fluent messages

Validation errors are stored as `ValidationError` values. Lahak prefixes the
error code with `validate-` and maps length variants to more specific keys:

| Validator rule | Fluent key |
| --- | --- |
| `length(min = ...)` | `validate-length-min` |
| `length(max = ...)` | `validate-length-max` |
| `length(min = ..., max = ...)` | `validate-length-min-max` |
| other codes | `validate-<code>` |

Add matching messages to `locales/<language>/form-errors.ftl`, for example:

```ftl
validate-length-min = Must be at least {$min} characters.
validate-length-max = Must be at most {$max} characters.
validate-email = Enter a valid email address.
validate-must-match = The values must match.
validate-login-failed = Invalid username or password.
```

Validator parameters are passed to Fluent by `TemplateMeta::to_fluent_args`,
so values such as `min` and `max` can be interpolated. See
[Internationalization](i18n.md) for locale setup and message lookup behavior.

## Validate again at trusted boundaries

HTTP validation improves feedback, but it is not a security boundary. Validate
before persistence or other sensitive operations as well, and perform business
rules that cannot be expressed as field attributes in the service/model layer.
Never rely on `required` or other browser validation attributes alone: clients
can submit requests without running browser JavaScript or HTML validation.
