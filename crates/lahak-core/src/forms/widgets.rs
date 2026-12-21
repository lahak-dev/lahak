use std::any::Any;
use std::fmt::Debug;
use std::sync::Arc;

use askama::Template;
use serde::{Deserialize, Deserializer};
use validator::ValidationError;

use crate::extractors::TemplateMeta;
use crate::i18n;

/// Choices for a multiple-choice field, populated by the application (usually
/// from the database), never by submitted form data.
///
/// Deserialization always yields an empty list, so the field does not need
/// `#[serde(skip)]`. The `LahakForm` derive also excludes it from rendering
/// when it is named by `#[widget(options = "...")]`.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Choices(pub Vec<(String, String)>);

impl Choices {
    /// Build a choice list from `(value, label)` pairs.
    pub fn new(choices: impl Into<Vec<(String, String)>>) -> Self {
        Self(choices.into())
    }
}

impl From<Vec<(String, String)>> for Choices {
    fn from(choices: Vec<(String, String)>) -> Self {
        Self(choices)
    }
}

impl<'de> Deserialize<'de> for Choices {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Consume and discard whatever the client sent for this key.
        serde::de::IgnoredAny::deserialize(deserializer)?;
        Ok(Self::default())
    }
}

/// A type usable as the source named by `#[widget(options = "...")]`.
pub trait ChoicesSource {
    /// Return the available `(value, label)` choices.
    fn choices(&self) -> Vec<(String, String)>;
}

impl ChoicesSource for Vec<(String, String)> {
    fn choices(&self) -> Vec<(String, String)> {
        self.clone()
    }
}

impl ChoicesSource for Choices {
    fn choices(&self) -> Vec<(String, String)> {
        self.0.clone()
    }
}

/// HTML attributes rendered by a widget.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attrs {
    pairs: Vec<(String, String)>,
}

impl Attrs {
    /// Create an empty attribute set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set an attribute, replacing an existing value with the same name.
    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        let name = name.into();
        let value = value.into();
        if let Some((_, existing)) = self.pairs.iter_mut().find(|(key, _)| *key == name) {
            *existing = value;
        } else {
            self.pairs.push((name, value));
        }
    }

    /// Return all attributes in insertion order.
    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    /// Return the value of an attribute, if present.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Return whether no attributes are set.
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// Merge an iterator of attributes into this set.
    pub fn extend<I, K, V>(&mut self, attrs: I)
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        for (name, value) in attrs {
            self.set(name, value);
        }
    }
}

/// CSS and JavaScript assets declared by a widget.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Media {
    /// Stylesheet paths required by the widget.
    pub css: Vec<String>,
    /// Script paths required by the widget.
    pub js: Vec<String>,
}

impl Media {
    /// Create an empty media list.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a stylesheet path.
    pub fn with_css(mut self, path: impl Into<String>) -> Self {
        self.css.push(path.into());
        self
    }

    /// Add a script path.
    pub fn with_js(mut self, path: impl Into<String>) -> Self {
        self.js.push(path.into());
        self
    }

    /// Merge another media list into this one.
    pub fn merge(mut self, other: Media) -> Self {
        self.css.extend(other.css);
        self.js.extend(other.js);
        self
    }

    /// Return whether the list contains no assets.
    pub fn is_empty(&self) -> bool {
        self.css.is_empty() && self.js.is_empty()
    }
}

/// The widget instance attached to one form field.
///
/// A widget is presentation configuration. Values, errors, generated IDs, and
/// choices are supplied at render time through [`BoundField`].
pub trait Widget: Debug + Send + Sync + 'static {
    /// Stable widget name, useful for diagnostics and tests.
    fn name(&self) -> &'static str;

    /// Render only the HTML control (input, select, textarea, ...).
    fn render_control(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String;

    /// Render the complete field, including its label, help text, and errors.
    fn render(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        let control = self.render_control(field, meta);
        render_field_layout(field, control, meta)
    }

    /// Return the CSS and JavaScript assets required by the widget.
    fn media(&self) -> Media {
        Media::default()
    }

    /// Return whether the widget requires `multipart/form-data` encoding.
    fn needs_multipart(&self) -> bool {
        false
    }

    /// Return whether the `required` HTML attribute should be rendered.
    fn use_required_attribute(&self) -> bool {
        true
    }
}

/// One field bound to the form data and validation errors for a request.
///
/// This is the render context passed to [`Widget::render_control`]. It mirrors
/// Django's `BoundField`: the widget describes presentation, while this type
/// carries the current value, selected choices, and errors.
#[derive(Clone, Debug)]
pub struct BoundField<'a> {
    /// Widget used to render the field.
    pub widget: Arc<dyn Widget>,
    /// HTML `id` for the field control.
    pub id: String,
    /// Form field name.
    pub name: String,
    /// Human-readable label.
    pub label: String,
    /// Optional help text shown below the control.
    pub help_text: Option<String>,
    /// Current submitted or initial value.
    pub value: String,
    /// Whether a checkbox or radio control is selected.
    pub checked: bool,
    /// Whether the field is required.
    pub required: bool,
    /// Whether the field is disabled.
    pub disabled: bool,
    /// Whether the field is read-only.
    pub readonly: bool,
    /// Available `(value, label)` choices.
    pub options: Vec<(String, String)>,
    /// Values selected in a multiple-choice control.
    pub selected_values: Vec<String>,
    /// Validation errors attached to this field.
    pub errors: Option<&'a [ValidationError]>,
}

impl<'a> BoundField<'a> {
    /// Return whether the field has validation errors.
    pub fn has_errors(&self) -> bool {
        self.errors.is_some_and(|errors| !errors.is_empty())
    }

    /// Return the field's validation errors, if any.
    pub fn get_errors(&self) -> Option<&'a [ValidationError]> {
        self.errors.filter(|errors| !errors.is_empty())
    }

    /// Return the help text, if present.
    pub fn help_text(&self) -> Option<&str> {
        self.help_text.as_deref()
    }

    /// Render the complete field through its widget.
    pub fn render(&self, meta: &TemplateMeta) -> String {
        self.widget.render(self, meta)
    }

    /// Render only the field's HTML control.
    pub fn render_control(&self, meta: &TemplateMeta) -> String {
        self.widget.render_control(self, meta)
    }

    /// Return the media required by the field's widget.
    pub fn media(&self) -> Media {
        self.widget.media()
    }

    /// Returns one translated message per validation error.
    pub fn error_messages(&self, meta: &TemplateMeta) -> Vec<String> {
        self.get_errors()
            .map(|errors| {
                errors
                    .iter()
                    .map(|error| {
                        meta.fluent_with_args(&error.code, meta.to_fluent_args(&error.params))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Return whether a choice value is selected.
    pub fn is_selected(&self, value: &str) -> bool {
        self.selected_values
            .iter()
            .any(|selected| selected == value)
            || self.value == value
    }

    /// Return whether the field's widget requires multipart form encoding.
    pub fn is_multipart(&self) -> bool {
        self.widget.needs_multipart()
    }

    /// Return whether the `required` attribute should be rendered.
    pub fn use_required_attribute(&self) -> bool {
        self.required && self.widget.use_required_attribute()
    }
}

macro_rules! impl_widget_attrs {
    ($name:ident) => {
        impl $name {
            /// Create the widget with default attributes.
            pub fn new() -> Self {
                Self::default()
            }

            /// Add or replace one HTML attribute.
            pub fn attr(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
                self.attrs.set(name, value);
                self
            }

            /// Add or replace several HTML attributes.
            pub fn attrs<I, K, V>(mut self, attrs: I) -> Self
            where
                I: IntoIterator<Item = (K, V)>,
                K: Into<String>,
                V: Into<String>,
            {
                self.attrs.extend(attrs);
                self
            }
        }
    };
}

macro_rules! input_widget {
    ($name:ident, $input_type:literal) => {
        #[doc = concat!("An `<input type=\"", $input_type, "\">` widget.")]
        #[derive(Clone, Debug, Default)]
        pub struct $name {
            attrs: Attrs,
        }

        impl_widget_attrs!($name);

        impl Widget for $name {
            fn name(&self) -> &'static str {
                stringify!($name)
            }

            fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
                InputTemplate {
                    field,
                    input_type: $input_type,
                    attrs: &self.attrs,
                    show_value: $input_type != "password",
                }
                .render()
                .expect("input widget template")
            }
        }
    };
}

input_widget!(TextInput, "text");
input_widget!(PasswordInput, "password");
input_widget!(EmailInput, "email");
input_widget!(URLInput, "url");
input_widget!(NumberInput, "number");
input_widget!(SearchInput, "search");
input_widget!(TelInput, "tel");
input_widget!(ColorInput, "color");
input_widget!(RangeInput, "range");
input_widget!(DateInput, "date");
input_widget!(DateTimeInput, "datetime-local");
input_widget!(TimeInput, "time");

/// A hidden form input.
#[derive(Clone, Debug, Default)]
pub struct HiddenInput {
    attrs: Attrs,
}

impl_widget_attrs!(HiddenInput);

impl Widget for HiddenInput {
    fn name(&self) -> &'static str {
        "HiddenInput"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        HiddenTemplate {
            field,
            attrs: &self.attrs,
        }
        .render()
        .expect("hidden widget template")
    }

    fn render(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        self.render_control(field, meta)
    }
}

/// Read-only display of a value, optionally followed by a link.
///
/// Used for fields that are shown but not editable, such as timestamps or a
/// password hash summary. The widget renders no form control, so the value is
/// never submitted or required.
#[derive(Clone, Debug, Default)]
pub struct DisplayText {
    link_url: Option<String>,
    link_text: Option<String>,
}

impl DisplayText {
    /// Create a display widget with no link.
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a link below the displayed value.
    ///
    /// `text` is a Fluent message ID resolved against the current catalog.
    pub fn link(mut self, url: impl Into<String>, text: impl Into<String>) -> Self {
        self.link_url = Some(url.into());
        self.link_text = Some(text.into());
        self
    }
}

impl Widget for DisplayText {
    fn name(&self) -> &'static str {
        "DisplayText"
    }

    fn render_control(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        render_with_meta(&DisplayTemplate { field }, meta)
    }

    fn render(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        let control = self.render_control(field, meta);
        render_display_layout(
            field,
            control,
            self.link_url.as_deref(),
            self.link_text.as_deref(),
            meta,
        )
    }

    fn use_required_attribute(&self) -> bool {
        false
    }
}

/// A file upload input that requires multipart form encoding.
#[derive(Clone, Debug, Default)]
pub struct FileInput {
    attrs: Attrs,
}

impl_widget_attrs!(FileInput);

impl Widget for FileInput {
    fn name(&self) -> &'static str {
        "FileInput"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        FileInputTemplate {
            field,
            attrs: &self.attrs,
        }
        .render()
        .expect("file input widget template")
    }

    fn needs_multipart(&self) -> bool {
        true
    }
}

/// A single checkbox input.
#[derive(Clone, Debug, Default)]
pub struct CheckboxInput {
    attrs: Attrs,
}

impl_widget_attrs!(CheckboxInput);

impl Widget for CheckboxInput {
    fn name(&self) -> &'static str {
        "CheckboxInput"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        CheckboxTemplate {
            field,
            attrs: &self.attrs,
        }
        .render()
        .expect("checkbox widget template")
    }

    fn render(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        let control = self.render_control(field, meta);
        render_checkbox_layout(field, control, meta)
    }
}

/// A multiline text input.
#[derive(Clone, Debug, Default)]
pub struct Textarea {
    attrs: Attrs,
    rows: Option<u32>,
    cols: Option<u32>,
}

impl_widget_attrs!(Textarea);

impl Textarea {
    /// Set the visible number of rows.
    pub fn rows(mut self, rows: u32) -> Self {
        self.rows = Some(rows);
        self
    }

    /// Set the visible number of columns.
    pub fn cols(mut self, cols: u32) -> Self {
        self.cols = Some(cols);
        self
    }
}

impl Widget for Textarea {
    fn name(&self) -> &'static str {
        "Textarea"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        TextareaTemplate {
            field,
            attrs: &self.attrs,
            rows: self.rows,
            cols: self.cols,
        }
        .render()
        .expect("textarea widget template")
    }
}

/// A single-choice `<select>` widget.
#[derive(Clone, Debug, Default)]
pub struct Select {
    attrs: Attrs,
    empty_label: Option<String>,
}

impl_widget_attrs!(Select);

impl Select {
    /// Add a leading empty option, typically used with an optional choice.
    pub fn empty_label(mut self, label: impl Into<String>) -> Self {
        self.empty_label = Some(label.into());
        self
    }
}

impl Widget for Select {
    fn name(&self) -> &'static str {
        "Select"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        SelectTemplate {
            field,
            attrs: &self.attrs,
            multiple: false,
            empty_label: self.empty_label.as_deref(),
        }
        .render()
        .expect("select widget template")
    }
}

/// A multiple-choice `<select>` widget.
#[derive(Clone, Debug, Default)]
pub struct SelectMultiple {
    attrs: Attrs,
}

impl_widget_attrs!(SelectMultiple);

impl Widget for SelectMultiple {
    fn name(&self) -> &'static str {
        "SelectMultiple"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        SelectTemplate {
            field,
            attrs: &self.attrs,
            multiple: true,
            empty_label: None,
        }
        .render()
        .expect("select multiple widget template")
    }
}

/// A multiple-choice widget with a filterable, two-pane selector.
///
/// Mirrors Django's `filter_horizontal` admin widget. The server renders a
/// regular `<select multiple>` so the field still works without JavaScript;
/// the bundled script enhances it into side-by-side Available and Chosen lists
/// with a filter input and add/remove controls.
#[derive(Clone, Debug, Default)]
pub struct FilteredSelectMultiple {
    attrs: Attrs,
}

impl_widget_attrs!(FilteredSelectMultiple);

impl Widget for FilteredSelectMultiple {
    fn name(&self) -> &'static str {
        "FilteredSelectMultiple"
    }

    fn render_control(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        let field_label = meta.fluent(&field.label);
        let available_label = meta.fluent_with_args(
            "filtered-select-available",
            crate::i18n_args!("field" => field_label.clone()),
        );
        let chosen_label = meta.fluent_with_args(
            "filtered-select-chosen",
            crate::i18n_args!("field" => field_label),
        );

        FilteredSelectTemplate {
            field,
            attrs: &self.attrs,
            available_label,
            chosen_label,
            filter_label: meta.fluent("filtered-select-filter"),
            filter_placeholder: meta.fluent("filtered-select-filter-placeholder"),
            add_label: meta.fluent("filtered-select-add"),
            remove_label: meta.fluent("filtered-select-remove"),
            required_message: meta.fluent("filtered-select-required"),
        }
        .render()
        .expect("filtered select widget template")
    }

    fn render(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        let control = self.render_control(field, meta);
        render_group_layout(field, control, meta)
    }

    fn media(&self) -> Media {
        Media::new()
            .with_css("/css/filtered-select.min.css")
            .with_js("/js/filtered-select.js")
    }
}

/// A group of radio buttons for single-choice fields.
#[derive(Clone, Debug, Default)]
pub struct RadioSelect {
    attrs: Attrs,
}

impl_widget_attrs!(RadioSelect);

impl Widget for RadioSelect {
    fn name(&self) -> &'static str {
        "RadioSelect"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        RadioTemplate {
            field,
            attrs: &self.attrs,
        }
        .render()
        .expect("radio widget template")
    }

    fn render(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        let control = self.render_control(field, meta);
        render_group_layout(field, control, meta)
    }
}

/// A group of checkboxes for multiple-choice fields.
#[derive(Clone, Debug, Default)]
pub struct CheckboxSelectMultiple {
    attrs: Attrs,
}

impl_widget_attrs!(CheckboxSelectMultiple);

impl Widget for CheckboxSelectMultiple {
    fn name(&self) -> &'static str {
        "CheckboxSelectMultiple"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        CheckboxMultipleTemplate {
            field,
            attrs: &self.attrs,
        }
        .render()
        .expect("checkbox multiple widget template")
    }

    fn render(&self, field: &BoundField<'_>, meta: &TemplateMeta) -> String {
        let control = self.render_control(field, meta);
        render_group_layout(field, control, meta)
    }

    fn use_required_attribute(&self) -> bool {
        // `required` on same-named checkboxes requires every checkbox to be
        // checked. A checkbox group cannot express "select at least one" with
        // the attribute, so it is never emitted for this widget.
        false
    }
}

fn render_field_layout(field: &BoundField<'_>, control: String, meta: &TemplateMeta) -> String {
    render_with_meta(
        &FieldTemplate {
            field,
            control,
            meta,
        },
        meta,
    )
}

fn render_checkbox_layout(field: &BoundField<'_>, control: String, meta: &TemplateMeta) -> String {
    render_with_meta(
        &CheckboxFieldTemplate {
            field,
            control,
            meta,
        },
        meta,
    )
}

fn render_group_layout(field: &BoundField<'_>, control: String, meta: &TemplateMeta) -> String {
    render_with_meta(
        &GroupFieldTemplate {
            field,
            control,
            meta,
        },
        meta,
    )
}

fn render_display_layout(
    field: &BoundField<'_>,
    control: String,
    link_url: Option<&str>,
    link_text: Option<&str>,
    meta: &TemplateMeta,
) -> String {
    render_with_meta(
        &DisplayFieldTemplate {
            field,
            control,
            link_url,
            link_text,
            meta,
        },
        meta,
    )
}

fn render_with_meta<T: Template>(template: &T, meta: &TemplateMeta) -> String {
    let values = [("meta", meta as &dyn Any)];
    template
        .render_with_values(&values)
        .expect("widget template render")
}

/// Render a standalone non-field error block.
pub fn render_non_field_errors(errors: &[ValidationError], meta: &TemplateMeta) -> String {
    if errors.is_empty() {
        return String::new();
    }

    render_with_meta(&NonFieldErrorsTemplate { errors, meta }, meta)
}

#[derive(Template)]
#[template(path = "form/_input.html")]
struct InputTemplate<'a> {
    field: &'a BoundField<'a>,
    input_type: &'static str,
    attrs: &'a Attrs,
    show_value: bool,
}

#[derive(Template)]
#[template(path = "form/_textarea.html")]
struct TextareaTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
    rows: Option<u32>,
    cols: Option<u32>,
}

#[derive(Template)]
#[template(path = "form/_checkbox.html")]
struct CheckboxTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
}

#[derive(Template)]
#[template(path = "form/_select.html")]
struct SelectTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
    multiple: bool,
    empty_label: Option<&'a str>,
}

#[derive(Template)]
#[template(path = "form/_radio.html")]
struct RadioTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
}

#[derive(Template)]
#[template(path = "form/_checkbox_multiple.html")]
struct CheckboxMultipleTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
}

#[derive(Template)]
#[template(path = "form/_hidden.html")]
struct HiddenTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
}

#[derive(Template)]
#[template(path = "form/_display.html")]
struct DisplayTemplate<'a> {
    field: &'a BoundField<'a>,
}

#[derive(Template)]
#[template(path = "form/_display_field.html")]
struct DisplayFieldTemplate<'a> {
    field: &'a BoundField<'a>,
    control: String,
    link_url: Option<&'a str>,
    link_text: Option<&'a str>,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_file_input.html")]
struct FileInputTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
}

#[derive(Template)]
#[template(path = "form/_field.html")]
struct FieldTemplate<'a> {
    field: &'a BoundField<'a>,
    control: String,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_checkbox_field.html")]
struct CheckboxFieldTemplate<'a> {
    field: &'a BoundField<'a>,
    control: String,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_filtered_select.html")]
struct FilteredSelectTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
    available_label: String,
    chosen_label: String,
    filter_label: String,
    filter_placeholder: String,
    add_label: String,
    remove_label: String,
    required_message: String,
}

#[derive(Template)]
#[template(path = "form/_group_field.html")]
struct GroupFieldTemplate<'a> {
    field: &'a BoundField<'a>,
    control: String,
    meta: &'a TemplateMeta,
}

#[derive(Template)]
#[template(path = "form/_non_field_errors.html")]
struct NonFieldErrorsTemplate<'a> {
    errors: &'a [ValidationError],
    meta: &'a TemplateMeta,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extractors::test_meta;

    fn field<'a>(widget: impl Widget) -> BoundField<'a> {
        BoundField {
            widget: Arc::new(widget) as Arc<dyn Widget>,
            id: "id_name".to_owned(),
            name: "name".to_owned(),
            label: "name".to_owned(),
            help_text: None,
            value: "alice".to_owned(),
            checked: false,
            required: true,
            disabled: false,
            readonly: false,
            options: Vec::new(),
            selected_values: Vec::new(),
            errors: None,
        }
    }

    #[test]
    fn text_input_renders_value_attributes_and_wrapper() {
        let field = field(TextInput::new().attr("autocomplete", "username"));
        let html = field.render(&test_meta());

        assert!(html.contains("id=\"id_name\""));
        assert!(html.contains("name=\"name\""));
        assert!(html.contains("value=\"alice\""));
        assert!(html.contains("type=\"text\""));
        assert!(html.contains("autocomplete=\"username\""));
        assert!(html.contains("<label for=\"id_name\">name</label>"));
        assert!(html.contains("required"));
    }

    #[test]
    fn password_input_never_renders_the_submitted_value() {
        let field = field(PasswordInput::new());
        let html = field.render(&test_meta());

        assert!(html.contains("type=\"password\""));
        assert!(!html.contains("alice"));
        assert!(!html.contains("value="));
    }

    #[test]
    fn checkbox_renders_checked_state_with_wrapping_label() {
        let mut field = field(CheckboxInput::new());
        field.value = "true".to_owned();

        let html = field.render(&test_meta());

        assert!(html.contains("type=\"checkbox\""));
        assert!(html.contains("checked"));
        assert!(html.contains("<label>"));
    }

    #[test]
    fn checkbox_multiple_renders_options_and_selected_values() {
        let mut field = field(CheckboxSelectMultiple::new());
        field.options = vec![
            ("one".to_owned(), "One".to_owned()),
            ("two".to_owned(), "Two".to_owned()),
        ];
        field.selected_values = vec!["two".to_owned()];

        let html = field.render(&test_meta());

        assert!(html.contains("<legend>name</legend>"));
        assert!(html.contains("value=\"one\""));
        assert!(html.contains("value=\"two\""));
        assert!(html.contains("checked"));
    }

    #[test]
    fn checkbox_multiple_does_not_mark_each_checkbox_required() {
        let mut field = field(CheckboxSelectMultiple::new());
        field.options = vec![
            ("one".to_owned(), "One".to_owned()),
            ("two".to_owned(), "Two".to_owned()),
        ];

        let html = field.render(&test_meta());

        assert!(!html.contains("required"));
    }

    #[test]
    fn select_multiple_marks_selected_values() {
        let mut field = field(SelectMultiple::new());
        field.options = vec![
            ("one".to_owned(), "One".to_owned()),
            ("two".to_owned(), "Two".to_owned()),
        ];
        field.selected_values = vec!["two".to_owned()];

        let html = field.render(&test_meta());

        assert!(html.contains("<select"));
        assert!(html.contains("multiple"));
        assert!(html.contains("value=\"two\" selected"));
    }

    #[test]
    fn field_errors_are_translated_by_the_default_wrapper() {
        let errors = vec![ValidationError::new("validate-email")];
        let mut field = field(TextInput::new());
        field.errors = Some(&errors);

        let html = field.render(&test_meta());

        assert!(html.contains("aria-invalid=\"true\""));
        assert!(html.contains("Enter a valid email address"));
    }

    #[test]
    fn non_field_errors_render_an_alert() {
        let errors = vec![ValidationError::new("validate-email")];
        let html = render_non_field_errors(&errors, &test_meta());

        assert!(html.contains("role=\"alert\""));
        assert!(html.contains("Enter a valid email address"));
    }

    #[derive(Debug)]
    struct CustomWidget;

    impl Widget for CustomWidget {
        fn name(&self) -> &'static str {
            "CustomWidget"
        }

        fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
            format!("<div class=\"custom\">{}</div>", field.value)
        }
    }

    #[test]
    fn custom_widgets_use_the_default_field_layout() {
        let field = field(CustomWidget);
        let html = field.render(&test_meta());

        assert!(html.contains("<div class=\"custom\">alice</div>"));
        assert!(html.contains("<fieldset>"));
        assert!(html.contains("<label for=\"id_name\">name</label>"));
    }

    #[test]
    fn select_marks_the_scalar_value_as_selected() {
        let mut field = field(Select::new());
        field.value = "two".to_owned();
        field.options = vec![
            ("one".to_owned(), "One".to_owned()),
            ("two".to_owned(), "Two".to_owned()),
        ];

        let html = field.render(&test_meta());

        assert!(html.contains("<select"));
        assert!(html.contains("value=\"two\" selected"));
    }

    #[test]
    fn radio_select_marks_the_selected_option() {
        let mut field = field(RadioSelect::new());
        field.options = vec![
            ("one".to_owned(), "One".to_owned()),
            ("two".to_owned(), "Two".to_owned()),
        ];
        field.selected_values = vec!["two".to_owned()];

        let html = field.render(&test_meta());

        assert!(html.contains("type=\"radio\""));
        assert!(html.contains("value=\"two\" checked"));
    }

    #[test]
    fn hidden_input_has_no_field_wrapper() {
        let field = field(HiddenInput::new());
        let html = field.render(&test_meta());

        assert!(html.contains("type=\"hidden\""));
        assert!(!html.contains("<fieldset"));
    }

    #[test]
    fn file_input_requires_multipart() {
        let field = field(FileInput::new());
        let html = field.render(&test_meta());

        assert!(html.contains("type=\"file\""));
        assert!(field.is_multipart());
    }

    #[test]
    fn help_text_is_rendered() {
        let mut field = field(TextInput::new());
        field.help_text = Some("name-help".to_owned());

        let html = field.render(&test_meta());

        assert!(html.contains("class=\"help-text\">name-help</small>"));
    }

    #[test]
    fn filtered_select_renders_options_selected_values_and_labels() {
        let mut field = field(FilteredSelectMultiple::new());
        field.label = "tags".to_owned();
        field.options = vec![
            ("one".to_owned(), "One".to_owned()),
            ("two".to_owned(), "Two".to_owned()),
        ];
        field.selected_values = vec!["two".to_owned()];

        let html = field.render(&test_meta());

        assert!(html.contains("<fieldset>"));
        assert!(html.contains("<legend>tags</legend>"));
        assert!(html.contains("data-filtered-select"));
        assert!(html.contains("name=\"name\""));
        assert!(html.contains("multiple"));
        assert!(html.contains("value=\"one\""));
        assert!(html.contains("value=\"two\" selected"));
        assert!(
            html.contains("data-label-available=\"Available \u{2068}tags\u{2069}\""),
            "{html}"
        );
        assert!(
            html.contains("data-label-chosen=\"Chosen \u{2068}tags\u{2069}\""),
            "{html}"
        );
        assert!(html.contains("data-label-filter=\"Filter\""), "{html}");
        assert!(
            html.contains("data-label-filter-placeholder=\"Filter…\""),
            "{html}"
        );
        assert!(html.contains("data-label-add=\"Add selected\""), "{html}");
        assert!(
            html.contains("data-label-remove=\"Remove selected\""),
            "{html}"
        );
        assert!(
            html.contains("data-label-required=\"Select at least one option.\""),
            "{html}"
        );
        assert!(html.contains("required"));
    }

    #[test]
    fn filtered_select_escapes_option_values_and_labels() {
        let malicious_value =
            "\" onmouseover=\"alert(1)\" data-x=\"<script>alert(2)</script>".to_owned();
        let malicious_label = "<img src=x onerror=alert(3)>".to_owned();
        let mut field = field(FilteredSelectMultiple::new());
        field.options = vec![(malicious_value.clone(), malicious_label.clone())];
        field.selected_values = vec![malicious_value];

        let html = field.render(&test_meta());

        assert!(!html.contains("<script>"), "{html}");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("onmouseover=\"alert"), "{html}");
        assert!(
            html.contains("&#60;script&#62;alert(2)&#60;/script&#62;"),
            "{html}"
        );
        assert!(
            html.contains("&#60;img src=x onerror=alert(3)&#62;"),
            "{html}"
        );
        assert!(
            html.contains("value=\"&#34; onmouseover=&#34;alert(1)"),
            "{html}"
        );
    }

    #[test]
    fn filtered_select_declares_media() {
        let media = FilteredSelectMultiple::new().media();
        assert_eq!(media.css, vec!["/css/filtered-select.min.css".to_owned()]);
        assert_eq!(media.js, vec!["/js/filtered-select.js".to_owned()]);
    }

    #[test]
    fn display_text_renders_a_read_only_value_and_link() {
        let mut field =
            field(DisplayText::new().link("/admin/user/1/change-password", "change-password"));
        field.value = "********".to_owned();
        field.help_text = Some("name-help".to_owned());

        let html = field.render(&test_meta());

        assert!(html.contains("<div class=\"readonly\">********</div>"));
        assert!(html.contains("href=\"/admin/user/1/change-password\""));
        assert!(html.contains("Change password"));
        assert!(html.contains("<label>name</label>"));
        assert!(!html.contains("<input"));
        assert!(!field.use_required_attribute());

        // The value comes first, then the help text, then the link.
        let value = html.find("********").unwrap();
        let help = html.find("name-help").unwrap();
        let link = html.find("href=").unwrap();
        assert!(value < help && help < link, "{html}");
    }
}
