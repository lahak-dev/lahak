use lahak::askama::Template;
use lahak::TemplateResponse;

use crate::core::extractors::TemplateMeta;
use crate::core::i18n;
use crate::core::i18n_args;
use crate::core::urls;

/// The {{project-name}} index template.
#[derive(Template, TemplateResponse)]
#[template(path = "{{crate_name}}/templates/index.html", askama = lahak::askama)]
pub struct IndexTemplate {
    meta: TemplateMeta,
    asset_url: &'static str,
}

/// Render the {{project-name}} index page.
pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate {
        meta,
        asset_url: "/static/{{project-name}}/css/app.min.css",
    }
}
