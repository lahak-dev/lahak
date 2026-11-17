use std::{borrow::Cow, collections::HashMap, fmt};

use fluent::FluentValue;
use fluent_templates::{LanguageIdentifier, Loader};

use crate::extractors::TemplateMeta;

/// Re-export used by [`i18n_args!`] so callers do not need a direct `fluent`
/// dependency.
#[doc(hidden)]
pub use fluent;

fluent_templates::static_loader! {
    pub static LOCALES = {
        locales: "./locales",
        fallback_language: "en-US",
    };
}

/// Translation context attached to requests routed through a registered app.
/// The app catalog is consulted before the global core catalog.
#[derive(Clone)]
pub struct AppTranslationContext {
    app_id: String,
    loader: Option<&'static (dyn Loader + Send + Sync)>,
}

impl AppTranslationContext {
    pub fn new(app_id: String, loader: Option<&'static (dyn Loader + Send + Sync)>) -> Self {
        Self { app_id, loader }
    }

    /// Stable app ID whose translations are active for this request.
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub(crate) fn try_lookup(
        &self,
        language: &LanguageIdentifier,
        text_id: &str,
    ) -> Option<String> {
        self.loader
            .and_then(|loader| loader.try_lookup(language, text_id))
            .or_else(|| LOCALES.try_lookup(language, text_id))
    }

    pub(crate) fn try_lookup_with_args(
        &self,
        language: &LanguageIdentifier,
        text_id: &str,
        args: &HashMap<Cow<'static, str>, FluentValue>,
    ) -> Option<String> {
        self.loader
            .and_then(|loader| loader.try_lookup_with_args(language, text_id, args))
            .or_else(|| LOCALES.try_lookup_with_args(language, text_id, args))
    }
}

impl fmt::Debug for AppTranslationContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppTranslationContext")
            .field("app_id", &self.app_id)
            .field("has_app_catalog", &self.loader.is_some())
            .finish()
    }
}

/// A helper macro to simplify creation of arguments for i18n translations.
///
/// It uses a `HashMap`, as expected by `TemplateMeta::fluent_with_args`.
///
/// # Example
///
/// ```rust,ignore
/// use crate::i18n_args;
///
/// let mut args = i18n_args![
///     "name" => "John",
///     "emailCount" => 5
/// ];
///
/// ```
#[macro_export]
macro_rules! i18n_args {
    ( $($key:expr => $value:expr),* ) => {
        {
            #[allow(unused_mut)]
            let mut args: std::collections::HashMap<std::borrow::Cow<'static, str>, $crate::i18n::fluent::FluentValue> = std::collections::HashMap::new();
            $(
                let _ = args.insert(std::borrow::Cow::Owned($key.to_string()), $value.into());
            )*
            args
        }
    };
}

/// Translates a message ID in an Askama template.
///
/// `TemplateResponse` supplies the template's `meta` field through Askama's
/// runtime values. Interpolation arguments are optional.
#[askama::filter_fn]
pub fn t(
    text_id: impl fmt::Display,
    values: &dyn askama::Values,
    #[optional(std::collections::HashMap::new())] args: HashMap<
        Cow<'static, str>,
        FluentValue<'filter>,
    >,
) -> askama::Result<String> {
    let meta = askama::get_value::<TemplateMeta>(values, "meta")?;
    let text_id = text_id.to_string();
    Ok(meta.fluent_with_args(&text_id, args))
}
