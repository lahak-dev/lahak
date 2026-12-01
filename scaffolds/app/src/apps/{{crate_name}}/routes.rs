use askama::Template;
use lahak::TemplateResponse;

use crate::core::extractors::TemplateMeta;
use crate::core::urls;

#[derive(Template, TemplateResponse)]
#[template(path = "{{crate_name}}/templates/index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
