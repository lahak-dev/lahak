# Widgets

`Widget` is Lahak's data model for one rendered form control. It contains the
control's name, label, current value, state, choices, and field errors. A form
returns `Vec<Widget<'_>>` from `get_widgets`; templates render each item with
`widget.render(&meta)`.

## Widget fields

| Field | Purpose |
| --- | --- |
| `id` | Select/custom-template HTML ID; derived widgets use `id_<field>`. |
| `name` | Submitted form field name. |
| `label` | Fluent message identifier for the label. |
| `input_type` | The control selected by `InputType`. |
| `value` | Current scalar value; also controls derived checkbox state. |
| `checked` | Explicit checkbox state. |
| `required` | Emits `required` on supported built-in controls. |
| `disabled`, `readonly` | Custom templates; built-in partials omit them. |
| `errors` | Validation errors associated with this field. |
| `options` | `(value, label)` pairs for multiple-choice controls. |
| `selected_values` | Values selected in multiple-choice controls. |

## Built-in input types

`InputType` supports `text`, `password`, `checkbox`, `radio`, `submit`,
`reset`, `button`, `hidden`, `image`, `file`, `select-multiple`,
`checkbox-multiple`, and `global`.

The renderer has specialized behavior for:

- **Hidden**: emits only a hidden input.
- **Checkbox**: emits a boolean input with value `true`.
- **SelectMultiple**: emits a `<select multiple>` from `options` and marks
  values in `selected_values` as selected.
- **CheckboxMultiple**: emits one checkbox for every option.
- **Global**: emits an alert containing errors under `__global__`.
- **Other types**: use the standard input partial.

Input types can be selected in a derived form:

```rust,ignore
#[widget(input_type = "password")]
pub password: String,
```

For derived forms, fields of type `bool` automatically become checkboxes.
Other fields default to text inputs. The derive macro does not infer
`required` from validation attributes; set it explicitly when browser-side
required behavior is wanted.

## Labels and translations

The default label is the field name converted to kebab case. For example,
`password_again` becomes `password-again`. Labels are passed to `i18n::t`, so
either add that identifier to the locale files or provide an explicit message
identifier:

```rust,ignore
#[widget(label = "account-email")]
pub email: String,
```

Choice labels in `options` are rendered by the multiple-choice partial. Treat
them as display text and populate them from trusted application data.

## Multiple values

For a multiple select or checkbox group, point the widget at another field that
holds the `(value, label)` choices. The field itself provides the selected
values:

```rust,ignore
#[widget(
    input_type = "checkbox-multiple",
    label = "Groups",
    options = "group_options"
)]
pub groups: Vec<String>,

pub group_options: WidgetChoices,
```

The field named by `options` is excluded from widget generation automatically;
it only provides choices. Using `WidgetChoices` keeps submitted data from
supplying those choices, because it always deserializes to an empty list. A
plain `Vec<(String, String)>` is also accepted, but then the field should carry
`#[serde(skip)]`.

Use `selected = "other_field"` when the selected values live somewhere other
than the field itself.

The same widget can also be built manually when the built-in derive is not a
good fit:

```rust,ignore
Widget {
    id: "id_groups".into(),
    name: "groups".into(),
    label: "Groups".into(),
    input_type: InputType::CheckboxMultiple,
    options: self.group_options.clone(),
    selected_values: self.groups.clone(),
    errors: self._form_errors.as_ref().and_then(|e| e.get("groups")),
    ..Widget::default()
}
```

The form decoder must also preserve repeated keys. `CsrfProtectedForm` does,
so a derived form decodes `groups=a&groups=b` into `Vec<String>` without custom
deserialization code. See [Forms](../forms.md#handling-a-request) for the
extractor and [Reserved fields](../forms.md#reserved-fields) for the fields the
derive never renders as widgets.

## Error display and accessibility

Widgets expose `has_errors()` and `get_errors()`. The built-in templates mark
invalid controls with `aria-invalid="true"` and render each translated error
below the control. Global errors use `role="alert"`. Custom templates should
preserve these relationships and keep errors visible without relying only on
color.
