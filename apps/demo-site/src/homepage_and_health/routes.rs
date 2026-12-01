use askama::Template;
use lahak::TemplateResponse;

use lahak::core::extractors::TemplateMeta;
use lahak::core::i18n;
use lahak::core::i18n::CurrentLanguage;
use lahak::core::i18n_args;
use lahak::core::urls;

use super::DemoTemplateMeta;

#[derive(Template, TemplateResponse)]
#[template(path = "index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}

pub async fn current_language(language: CurrentLanguage) -> String {
    format!("{}/{}", language.code, language.direction)
}
