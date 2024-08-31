use askama::Template;

use crate::core::extractors::TemplateMeta;
use crate::fluent_args;

#[derive(Template)]
#[template(path = "index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
