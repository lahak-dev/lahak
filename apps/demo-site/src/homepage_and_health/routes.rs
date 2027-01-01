use lahak::askama::Template;
use lahak::TemplateResponse;

use lahak::axum::extract::State;
use lahak::axum::http::HeaderMap;
use lahak::axum::response::Response;
use lahak::core::extractors::TemplateMeta;
use lahak::core::feed::{Feed, FeedFormat, FeedItem};
use lahak::core::i18n;
use lahak::core::i18n::CurrentLanguage;
use lahak::core::i18n_args;
use lahak::core::state::AppState;
use lahak::core::urls;
use lahak::time::OffsetDateTime;

#[derive(Template, TemplateResponse)]
#[template(path = "index.html", askama = lahak::askama)]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}

pub async fn current_language(language: CurrentLanguage) -> String {
    format!("{}/{}", language.code, language.direction)
}

/// RSS 2.0 feed for the demo site.
pub async fn feed_rss(State(state): State<AppState>, headers: HeaderMap) -> Response {
    feed_response(&state, FeedFormat::Rss2, &headers)
}

/// Atom 1.0 feed for the demo site.
pub async fn feed_atom(State(state): State<AppState>, headers: HeaderMap) -> Response {
    feed_response(&state, FeedFormat::Atom1, &headers)
}

fn feed_response(state: &AppState, format: FeedFormat, headers: &HeaderMap) -> Response {
    let base = state.settings.application.base_url.trim_end_matches('/');
    let self_path = match format {
        FeedFormat::Rss2 => "/feed.rss",
        FeedFormat::Atom1 => "/feed.atom",
    };
    let items = vec![
        FeedItem::new("Hello, Lahak", "/")
            .published(OffsetDateTime::from_unix_timestamp(1_798_194_600).expect("valid timestamp"))
            .description_html("<p>This is the Lahak demo site.</p>"),
        FeedItem::new("Lahak documentation", "https://docs.lahak.dev/")
            .published(OffsetDateTime::from_unix_timestamp(1_796_115_600).expect("valid timestamp"))
            .description_html("<p>Guides, reference, and the Getting Started tutorial.</p>"),
    ];

    Feed::new("Lahak demo", "/", "News from the Lahak demo site")
        .base_url(base)
        .self_link(format!("{base}{self_path}"))
        .language("en")
        .items(items)
        .respond(format, headers)
}
