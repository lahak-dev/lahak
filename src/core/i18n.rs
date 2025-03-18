fluent_templates::static_loader! {
    pub static LOCALES = {
        locales: "./locales",
        fallback_language: "en-US",
    };
}

/// A helper macro to simplify creation of args for fluent-templates.
///
/// They differ from fluent's `fluent_args` by using a HashMap, instead of FluentArgs
///
/// # Example
///
/// ```rust,ignore
/// use crate::fluent_args;
///
/// let mut args = fluent_args![
///     "name" => "John",
///     "emailCount" => 5
/// ];
///
/// ```
#[macro_export]
macro_rules! fluent_args {
    ( $($key:expr => $value:expr),* ) => {
        {
            let mut args: std::collections::HashMap<std::borrow::Cow<'static, str>, fluent::FluentValue> = std::collections::HashMap::new();
            $(
                let _ = args.insert(std::borrow::Cow::Owned($key.to_string()), $value.into());
            )*
            args
        }
    };
}
