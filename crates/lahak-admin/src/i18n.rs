#[allow(missing_docs)]
mod locale_data {
    fluent_templates::static_loader! {
        pub static LOCALES = {
            locales: "./locales",
            fallback_language: "en-US",
        };
    }
}

pub use locale_data::LOCALES;
