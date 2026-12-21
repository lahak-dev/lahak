# Widgets

Lahak's form rendering follows Django's split:

- A **widget** describes presentation: the control, its HTML attributes, and
  optional media or multipart requirements.
- A **bound field** (`BoundField`) joins a widget with one request's value,
  selected choices, generated ID, label, help text, and validation errors.
- A **form** returns one bound field per rendered form field from
  `LahakForm::fields`.

A widget does not store the submitted value or the available choices. Those
belong to the form and are supplied to the widget at render time.

## Built-in widgets

| Widget | HTML |
| --- | --- |
| `TextInput` | `<input type="text">` |
| `PasswordInput` | `<input type="password">` |
| `EmailInput`, `URLInput` | email and URL inputs |
| `NumberInput` | `<input type="number">` |
| `SearchInput`, `TelInput`, `ColorInput`, `RangeInput` | matching HTML inputs |
| `DateInput`, `DateTimeInput`, `TimeInput` | date and time inputs |
| `HiddenInput` | hidden input with no wrapper |
| `FileInput` | file input, marks the form as multipart |
| `CheckboxInput` | single boolean checkbox |
| `DisplayText` | read-only value, optionally with a link |
| `Textarea` | `<textarea>` |
| `Select` | single `<select>` |
| `SelectMultiple` | `<select multiple>` |
| `FilteredSelectMultiple` | searchable, two-pane multiple select |
| `RadioSelect` | a radio group |
| `CheckboxSelectMultiple` | a checkbox group |

Widgets are configured with builder methods:

```rust,ignore
#[widget(TextInput::new().attr("autocomplete", "username"))]
pub username: String,

#[widget(Textarea::new().rows(6).cols(80))]
pub body: String,

#[widget(Select::new().empty_label("Choose a group"))]
#[widget(options = "group_options")]
pub group: String,
```

`attr` sets an HTML attribute and replaces an existing value with the same
name. Use the second `attrs` builder for bulk attributes:

```rust,ignore
TextInput::new().attrs([
    ("autocomplete", "email"),
    ("inputmode", "email"),
])
```

The default wrapper renders a `<fieldset>`, a `<label for="id_...">`, the
control, optional help text, and translated field errors. Checkbox and
multiple-choice widgets use label/legend layouts appropriate to their controls.
`HiddenInput` renders only the hidden input.

`DisplayText` shows a value that cannot be edited, such as a timestamp or a
redacted password. It renders no form control, is never required, and can add a
link below the value:

```rust,ignore
#[serde(skip)]
#[widget(DisplayText::new().link(self.change_url.clone(), "change-link"))]
pub password_display: String,
```

## Widget attributes

The derive accepts a widget expression plus named field options:

```rust,ignore
#[widget(
    Textarea::new().rows(4),
    label = "message",
    help_text = "message-help",
    required = true,
)]
pub message: String,

#[widget(disabled = true)]
pub account_id: String,
```

- `label` is a Fluent message identifier. The default is the field name in
  kebab case, so `password_again` becomes `password-again`.
- `help_text` is a Fluent message identifier rendered below the control.
- `required` defaults to `true` for non-`Option` fields and `false` for
  `Option<T>` and `bool`. A required checkbox must be checked before the form
  can be submitted, so boolean flags are optional unless you opt in. Override
  it when browser-side required behavior differs from the Rust type.
- `disabled` and `readonly` are emitted by the built-in widgets.
- `skip` excludes the field from rendering.

`CheckboxSelectMultiple` never emits the HTML `required` attribute. On
same-named checkboxes the attribute would require every checkbox to be checked,
not at least one. Validate a minimum selection in form validation instead.

`FilteredSelectMultiple` mirrors Django's `filter_horizontal` admin widget. It
renders a regular `<select multiple>` so the field still works without
JavaScript, then enhances it into Available and Chosen lists with a filter
input. The framework's base templates load the widget's CSS and JavaScript,
and `form.media()` also exposes them for custom base templates. Use it when a
choice list is long enough that scanning a checkbox grid becomes tedious:

```rust,ignore
#[widget(FilteredSelectMultiple::new(), options = "group_options")]
pub groups: Vec<String>,
```

## Widget inference

When no widget expression is supplied, the derive chooses one from the Rust
type:

| Field type | Default widget |
| --- | --- |
| `bool` | `CheckboxInput`, not required by default |
| integer and float types | `NumberInput` |
| `String` | `TextInput` |
| `Option<T>` | widget for `T`, not required |
| scalar with `options` | `Select` |
| `Vec<T>` with `options` | `SelectMultiple` |
| `Vec<T>` without `options` | compile error |

Use an explicit widget when a different control is wanted, for example
`EmailInput`, `PasswordInput`, or `CheckboxSelectMultiple`.

## Multiple values and choices

Choices are field data, not widget configuration. Point a field at another
field that holds the available `(value, label)` choices:

```rust,ignore
#[widget(CheckboxSelectMultiple::new(), options = "group_options")]
pub groups: Vec<String>,

pub group_options: Choices,
```

The field named by `options` is excluded from rendering automatically and can
be a `Choices` or a plain `Vec<(String, String)>`. `Choices` deserializes to an
empty list, so submitted data cannot supply the choices. A plain vector should
carry `#[serde(skip)]`.

The annotated field supplies the selected values. For a scalar choice field,
its value is selected; for a `Vec` field, `selected_values` is used. Use
`selected = "other_field"` when the selection lives somewhere else.

Choice values are validated against the options during `is_valid`. Populate
dynamic choices first; the admin flow calls `AdminForm::prepare` before
validation.

For a single select, `group_options` and a scalar field work the same way:

```rust,ignore
#[widget(Select::new().empty_label("Choose"), options = "group_options")]
pub group: Option<String>,

pub group_options: Choices,
```

## Custom widgets

Implement `Widget` to add a third-party control. Widgets render only the
control; the default `render` implementation supplies the label, help text,
and error wrapper:

```rust,ignore
use lahak::core::extractors::TemplateMeta;
use lahak::core::forms::{BoundField, Media, Widget};

#[derive(Debug)]
pub struct DateRange {
    pub separator: &'static str,
}

impl Widget for DateRange {
    fn name(&self) -> &'static str {
        "DateRange"
    }

    fn render_control(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        // `field.value`, `field.options`, `field.selected_values`, and
        // `field.get_errors()` are available here.
        format!(
            "<input name=\"{}_start\">{}<input name=\"{}_end\">",
            field.name, self.separator, field.name
        )
    }

    fn media(&self) -> Media {
        Media::new().with_css("/static/date-range/date-range.css")
    }
}
```

Attach it directly in the form:

```rust,ignore
#[widget(DateRange { separator: " – " })]
pub period: String,
```

The renderer is responsible for escaping any untrusted values it inserts.
Widgets that want translated output can call `meta.fluent(...)` or
`meta.fluent_with_args(...)`; `field.error_messages(meta)` returns translated
error text.

Override `Widget::render` only when the default label/error layout is not
appropriate, as the built-in checkbox and choice widgets do. A custom widget
can also override `media`, `needs_multipart`, and `use_required_attribute`.

## Media and multipart forms

`Widget::media` declares CSS and JavaScript paths. Collect them with
`form.media()` and use them in the page's base template. Media injection is not
automatic; it is a host template decision.

`FileInput` returns `true` from `needs_multipart`, which makes
`form.is_multipart()` true. Form templates should render
`enctype="multipart/form-data"` in that case.

## Error display and accessibility

`BoundField::has_errors` and `BoundField::get_errors` expose field errors.
`get_errors` returns only non-empty error lists. The default wrapper marks the
field with `aria-invalid="true"` and renders each translated message below the
control. Non-field errors use `form.non_field_errors()` or the ready-to-render
`form.render_non_field_errors(&meta)`; the default block uses `role="alert"`.

Custom widgets should preserve the accessible label/error relationship. Keep
errors visible without relying only on color.
