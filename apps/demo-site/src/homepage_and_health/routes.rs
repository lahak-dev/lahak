use askama::Template;
use lahak::TemplateResponse;

use lahak::core::extractors::TemplateMeta;
use lahak::core::i18n;
use lahak::core::i18n_args;

#[derive(Template, TemplateResponse)]
#[template(path = "index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
