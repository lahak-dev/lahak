use askama::Template;
use lahak_core::extractors::TemplateMeta;
use lahak_core::i18n;
use lahak_core::i18n_args;
use lahak_derive::TemplateResponse;

#[derive(Template, TemplateResponse)]
#[template(path = "{{crate_name}}/templates/index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
