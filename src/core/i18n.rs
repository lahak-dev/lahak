fluent_templates::static_loader! {
    pub static LOCALES = {
        locales: "./locales",
        fallback_language: "en-US",
    };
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
            let mut args: std::collections::HashMap<std::borrow::Cow<'static, str>, fluent::FluentValue> = std::collections::HashMap::new();
            $(
                let _ = args.insert(std::borrow::Cow::Owned($key.to_string()), $value.into());
            )*
            args
        }
    };
}
