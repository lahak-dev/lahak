use askama::Template;
use lahak_derive::TemplateResponse;

use lahak_core::extractors::TemplateMeta;
use lahak_core::i18n;
use lahak_core::i18n_args;

#[derive(Template, TemplateResponse)]
#[template(path = "index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
