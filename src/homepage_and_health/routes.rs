use askama::Template;
use lahak_derive::TemplateResponse;

use crate::core::extractors::TemplateMeta;
use crate::fluent_args;

#[derive(Template, TemplateResponse)]
#[template(path = "index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
