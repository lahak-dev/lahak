use syn::{Attribute, Ident, LitStr};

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

    Ok(field.unwrap_or_else(|| Ident::new(DEFAULT_CSRF_FIELD, proc_macro2::Span::call_site())))
}

/// Parse the container-level form attributes that name reserved fields.
///
/// Both fields are excluded from widget generation:
///
/// - `errors` defaults to `_form_errors`
/// - the CSRF token field defaults to `authentication_token`
pub fn form_fields(attrs: &[Attribute]) -> syn::Result<(Ident, Ident)> {
    let mut errors = Ident::new(DEFAULT_ERRORS_FIELD, proc_macro2::Span::call_site());
    let mut csrf = Ident::new(DEFAULT_CSRF_FIELD, proc_macro2::Span::call_site());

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

fn parse_field_name(value: &LitStr) -> syn::Result<Ident> {
    let name = value.value();

    syn::parse_str::<Ident>(&name)
        .map_err(|_| syn::Error::new_spanned(value, format!("`{name}` is not a valid field name")))
}
