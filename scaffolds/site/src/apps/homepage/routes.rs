use lahak::askama::Template;
use lahak::TemplateResponse;

use crate::core::extractors::TemplateMeta;
use crate::core::i18n;
use crate::core::i18n_args;
use crate::core::urls;

/// The homepage template.
#[derive(Template, TemplateResponse)]
#[template(path = "homepage/templates/index.html", askama = lahak::askama)]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

/// Render the homepage.
pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
