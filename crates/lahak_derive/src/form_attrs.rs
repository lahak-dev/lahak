use proc_macro2::Span;
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, Expr, Field, Ident, LitBool, LitStr, Token};

pub const DEFAULT_CSRF_FIELD: &str = "authentication_token";
pub const DEFAULT_ERRORS_FIELD: &str = "_form_errors";

/// Parse the container-level `#[csrf(field = "...")]` attribute, falling back
/// to the default field name when the attribute is absent.
pub fn csrf_field(attrs: &[Attribute]) -> syn::Result<Ident> {
    let mut field = None;

    for attr in attrs {
        if attr.path().is_ident("csrf") {
            field = Some(parse_csrf_attr(attr)?);
        }
    }

    Ok(field.unwrap_or_else(|| Ident::new(DEFAULT_CSRF_FIELD, Span::call_site())))
}

/// Parse the container-level form attributes that name reserved fields.
///
/// Both fields are excluded from field generation:
///
/// - `errors` defaults to `_form_errors`
/// - the CSRF token field defaults to `authentication_token`
pub fn form_fields(attrs: &[Attribute]) -> syn::Result<(Ident, Ident)> {
    let mut errors = Ident::new(DEFAULT_ERRORS_FIELD, Span::call_site());
    let mut csrf = Ident::new(DEFAULT_CSRF_FIELD, Span::call_site());

    for attr in attrs {
        if attr.path().is_ident("lahak_form") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("errors") {
                    let value: LitStr = meta.value()?.parse()?;
                    errors = parse_field_name(&value)?;
                    Ok(())
                } else {
                    Err(meta.error(
                        "unsupported `lahak_form` attribute; expected `errors = \"field_name\"`",
                    ))
                }
            })?;
        } else if attr.path().is_ident("csrf") {
            csrf = parse_csrf_attr(attr)?;
        }
    }

    Ok((errors, csrf))
}

fn parse_csrf_attr(attr: &Attribute) -> syn::Result<Ident> {
    let mut field = None;

    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("field") {
            let value: LitStr = meta.value()?.parse()?;
            field = Some(parse_field_name(&value)?);
            Ok(())
        } else {
            Err(meta.error("unsupported `csrf` attribute; expected `field = \"field_name\"`"))
        }
    })?;

    field.ok_or_else(|| {
        syn::Error::new_spanned(attr, "`csrf` attribute requires `field = \"field_name\"`")
    })
}

pub fn parse_field_name(value: &LitStr) -> syn::Result<Ident> {
    let name = value.value();

    syn::parse_str::<Ident>(&name)
        .map_err(|_| syn::Error::new_spanned(value, format!("`{name}` is not a valid field name")))
}

/// Parsed `#[widget(...)]` field attributes.
#[derive(Debug, Default)]
pub struct WidgetAttrs {
    /// Optional widget expression, e.g. `Textarea::new().rows(4)`.
    pub widget: Option<Expr>,
    pub label: Option<String>,
    pub help_text: Option<String>,
    pub required: Option<bool>,
    pub disabled: Option<bool>,
    pub readonly: Option<bool>,
    /// Name of a field holding the available `(value, label)` choices.
    pub options: Option<String>,
    /// Name of the field holding selected values. Defaults to the annotated field.
    pub selected: Option<String>,
    pub skip: bool,
}

impl WidgetAttrs {
    fn merge(&mut self, other: WidgetAttrs) -> syn::Result<()> {
        if let Some(widget) = other.widget {
            if self.widget.is_some() {
                return Err(syn::Error::new_spanned(
                    widget,
                    "only one widget expression may be declared per field",
                ));
            }
            self.widget = Some(widget);
        }

        if other.label.is_some() {
            self.label = other.label;
        }
        if other.help_text.is_some() {
            self.help_text = other.help_text;
        }
        if other.required.is_some() {
            self.required = other.required;
        }
        if other.disabled.is_some() {
            self.disabled = other.disabled;
        }
        if other.readonly.is_some() {
            self.readonly = other.readonly;
        }
        if other.options.is_some() {
            self.options = other.options;
        }
        if other.selected.is_some() {
            self.selected = other.selected;
        }
        self.skip |= other.skip;

        Ok(())
    }
}

/// Parse every `#[widget(...)]` attribute on a field.
pub fn widget_attrs(field: &Field) -> syn::Result<WidgetAttrs> {
    let mut attrs = WidgetAttrs::default();

    for attr in &field.attrs {
        if !attr.path().is_ident("widget") {
            continue;
        }

        let parsed = match &attr.meta {
            syn::Meta::Path(_) => WidgetAttrs::default(),
            syn::Meta::List(list) => syn::parse2::<WidgetAttrs>(list.tokens.clone())?,
            syn::Meta::NameValue(_) => {
                return Err(syn::Error::new_spanned(
                    attr,
                    "`widget` must be written as `#[widget(...)]`",
                ));
            }
        };

        attrs.merge(parsed)?;
    }

    Ok(attrs)
}

impl Parse for WidgetAttrs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut attrs = WidgetAttrs::default();

        while !input.is_empty() {
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
                continue;
            }

            // A named option is an identifier followed by `=`. A bare `skip`
            // is accepted as a flag, matching `#[widget(skip)]` ergonomics.
            let fork = input.fork();
            let is_named = fork.parse::<Ident>().is_ok() && fork.peek(Token![=]);
            let is_skip_flag = input.peek(Ident)
                && input
                    .fork()
                    .parse::<Ident>()
                    .is_ok_and(|ident| ident == "skip");

            if is_named {
                let name: Ident = input.parse()?;
                input.parse::<Token![=]>()?;

                match name.to_string().as_str() {
                    "label" => attrs.label = Some(input.parse::<LitStr>()?.value()),
                    "help_text" => attrs.help_text = Some(input.parse::<LitStr>()?.value()),
                    "options" => attrs.options = Some(input.parse::<LitStr>()?.value()),
                    "selected" => attrs.selected = Some(input.parse::<LitStr>()?.value()),
                    "required" => attrs.required = Some(input.parse::<LitBool>()?.value()),
                    "disabled" => attrs.disabled = Some(input.parse::<LitBool>()?.value()),
                    "readonly" => attrs.readonly = Some(input.parse::<LitBool>()?.value()),
                    "skip" => attrs.skip = input.parse::<LitBool>()?.value(),
                    "widget" => attrs.widget = Some(input.parse::<Expr>()?),
                    other => {
                        return Err(syn::Error::new_spanned(
                            name,
                            format!(
                                "unsupported `widget` option `{other}`; expected `label`, \
                                 `help_text`, `required`, `disabled`, `readonly`, `options`, \
                                 `selected`, `skip`, or a widget expression"
                            ),
                        ));
                    }
                }
            } else if is_skip_flag {
                input.parse::<Ident>()?;
                attrs.skip = true;
            } else {
                if attrs.widget.is_some() {
                    return Err(input.error("only one widget expression may be declared"));
                }
                attrs.widget = Some(input.parse::<Expr>()?);
            }
        }

        Ok(attrs)
    }
}
