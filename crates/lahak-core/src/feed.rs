//! Syndication feed generation for RSS 2.0 and Atom 1.0.
//!
//! [`Feed`] renders a feed document from application-supplied [`FeedItem`]
//! values. It does not query a database or assume a content model: the
//! application loads items with its own SQL (or any other source), maps them to
//! [`FeedItem`]s, and registers a route that returns [`Feed::respond`] (or
//! [`Feed::response`] when conditional requests are not needed).
//!
//! The library owns the parts that are identical for every site: XML escaping
//! (including the double-escaping of HTML summaries), RFC 2822 and RFC 3339
//! dates, absolute URL resolution, self links, GUID defaults, and response
//! headers.
//!
//! # Example
//!
//! ```rust,ignore
//! use lahak::axum::extract::State;
//! use lahak::axum::http::HeaderMap;
//! use lahak::axum::response::Response;
//! use lahak::core::feed::{Feed, FeedFormat, FeedItem};
//! use lahak::core::state::AppState;
//!
//! async fn feed_route(State(state): State<AppState>, headers: HeaderMap) -> Response {
//!     let base = state.settings.application.base_url.trim_end_matches('/');
//!     let items = vec![
//!         FeedItem::new("Release 1.2", format!("{base}/releases/1-2/"))
//!             .published(/* OffsetDateTime */),
//!     ];
//!
//!     Feed::new("Example news", format!("{base}/news/"), "News from Example")
//!         .self_link(format!("{base}/news/feed.rss"))
//!         .language("en")
//!         .items(items)
//!         .respond(FeedFormat::Rss2, &headers)
//! }
//! ```

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::http::cache::{cacheable, ETag, LastModified, Validators};
use askama::Template;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use time::format_description::well_known::{Rfc2822, Rfc3339};
use time::{Date, OffsetDateTime};

/// The syndication format used to render a [`Feed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedFormat {
    /// RSS 2.0, served as `application/rss+xml; charset=utf-8`.
    Rss2,
    /// Atom 1.0, served as `application/atom+xml; charset=utf-8`.
    Atom1,
}

impl FeedFormat {
    /// The response content type for this format.
    pub const fn content_type(self) -> &'static str {
        match self {
            Self::Rss2 => "application/rss+xml; charset=utf-8",
            Self::Atom1 => "application/atom+xml; charset=utf-8",
        }
    }
}

/// Errors returned while rendering a feed.
#[derive(Debug, thiserror::Error)]
pub enum FeedError {
    /// The feed template could not be rendered.
    #[error("failed to render feed: {0}")]
    Render(#[from] askama::Error),
}

/// An author or creator associated with a feed or item.
///
/// In RSS 2.0 a name and email produce `<author>email (name)</author>`, an
/// email alone produces `<author>email</author>`, and a name alone produces
/// `<dc:creator>` with the Dublin Core namespace declared on the root element.
/// Atom emits `<author>` with `<name>`, `<email>`, and `<uri>` as available.
#[derive(Clone, Debug, Default)]
pub struct Author {
    name: Option<String>,
    email: Option<String>,
    link: Option<String>,
}

impl Author {
    /// Create an author with a display name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            email: None,
            link: None,
        }
    }

    /// Set the author's email address.
    pub fn email(mut self, email: impl Into<String>) -> Self {
        self.email = Some(email.into());
        self
    }

    /// Set the author's home page URL.
    pub fn link(mut self, link: impl Into<String>) -> Self {
        self.link = Some(link.into());
        self
    }
}

/// A media attachment for a feed item, such as a podcast episode.
#[derive(Clone, Debug, Default)]
pub struct Enclosure {
    url: String,
    mime_type: String,
    length: u64,
}

impl Enclosure {
    /// Create an enclosure with a URL and MIME type.
    ///
    /// The length defaults to `0`, which RSS 2.0 accepts when the size is
    /// unknown.
    pub fn new(url: impl Into<String>, mime_type: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            mime_type: mime_type.into(),
            length: 0,
        }
    }

    /// Set the attachment size in bytes.
    pub fn length(mut self, length: u64) -> Self {
        self.length = length;
        self
    }
}

/// An XML stylesheet processing instruction for a feed.
///
/// Browsers that support XSLT render a styled feed page when the processing
/// instruction is present. The MIME type defaults to `text/xsl`; the optional
/// media query is omitted unless set.
#[derive(Clone, Debug, Default)]
pub struct Stylesheet {
    href: String,
    mime_type: String,
    media: Option<String>,
}

impl Stylesheet {
    /// Create a stylesheet reference. The MIME type defaults to `text/xsl`.
    pub fn new(href: impl Into<String>) -> Self {
        Self {
            href: href.into(),
            mime_type: "text/xsl".to_owned(),
            media: None,
        }
    }

    /// Override the stylesheet MIME type.
    pub fn mime_type(mut self, mime_type: impl Into<String>) -> Self {
        self.mime_type = mime_type.into();
        self
    }

    /// Set the media query for the stylesheet.
    pub fn media(mut self, media: impl Into<String>) -> Self {
        self.media = Some(media.into());
        self
    }
}

/// One entry in a [`Feed`].
///
/// Items are plain records: the application decides which rows belong in the
/// feed, in which order, and how many. Titles are treated as plain text and
/// escaped by the renderer; [`FeedItem::description_html`] is treated as HTML
/// and XML-escaped so that feed readers decode it back to markup.
#[derive(Clone, Debug)]
pub struct FeedItem {
    title: String,
    link: String,
    guid: Option<String>,
    guid_is_permalink: Option<bool>,
    published: Option<OffsetDateTime>,
    updated: Option<OffsetDateTime>,
    description_html: Option<String>,
    author: Option<Author>,
    categories: Vec<String>,
    enclosure: Option<Enclosure>,
    comments: Option<String>,
}

impl FeedItem {
    /// Create an item with a title and link.
    ///
    /// The link is the item's absolute URL. If it is relative and the feed has
    /// a [`base_url`](Feed::base_url), it is resolved against that base.
    pub fn new(title: impl Into<String>, link: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            link: link.into(),
            guid: None,
            guid_is_permalink: None,
            published: None,
            updated: None,
            description_html: None,
            author: None,
            categories: Vec::new(),
            enclosure: None,
            comments: None,
        }
    }

    /// Set a stable identifier for the item.
    ///
    /// Defaults to the item link. Set an explicit GUID when the link may
    /// change (for example during a URL redesign) so feed readers keep
    /// recognizing existing items.
    pub fn guid(mut self, guid: impl Into<String>) -> Self {
        self.guid = Some(guid.into());
        self
    }

    /// Control the RSS `isPermaLink` attribute on the GUID element.
    ///
    /// By default the attribute is `true` when the GUID is omitted or equals
    /// the item link, and `false` for a custom GUID.
    pub fn guid_is_permalink(mut self, is_permalink: bool) -> Self {
        self.guid_is_permalink = Some(is_permalink);
        self
    }

    /// Set the publication timestamp.
    pub fn published(mut self, published: OffsetDateTime) -> Self {
        self.published = Some(published);
        self
    }

    /// Set the publication date, interpreted as midnight UTC.
    ///
    /// Use this for sources that store only a calendar day rather than a
    /// timestamp.
    pub fn published_date(mut self, date: Date) -> Self {
        self.published = Some(midnight_utc(date));
        self
    }

    /// Set the last-updated timestamp.
    ///
    /// Atom renders it as `<updated>`; RSS 2.0 has no updated element, so it
    /// is used for `<pubDate>` when no publication timestamp is set.
    pub fn updated(mut self, updated: OffsetDateTime) -> Self {
        self.updated = Some(updated);
        self
    }

    /// Set the last-updated date, interpreted as midnight UTC.
    pub fn updated_date(mut self, date: Date) -> Self {
        self.updated = Some(midnight_utc(date));
        self
    }

    /// Set the item summary as HTML.
    ///
    /// Pass raw HTML; the renderer XML-escapes it so that readers decode the
    /// markup (the same double-escaping behavior as Django's feed framework).
    /// Pass an empty string to omit the summary.
    pub fn description_html(mut self, html: impl Into<String>) -> Self {
        let html = html.into();
        self.description_html = if html.is_empty() { None } else { Some(html) };
        self
    }

    /// Set the item author.
    pub fn author(mut self, author: Author) -> Self {
        self.author = Some(author);
        self
    }

    /// Add a category or tag.
    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.categories.push(category.into());
        self
    }

    /// Add several categories or tags.
    pub fn categories<I, S>(mut self, categories: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.categories
            .extend(categories.into_iter().map(Into::into));
        self
    }

    /// Attach a media enclosure.
    pub fn enclosure(mut self, enclosure: Enclosure) -> Self {
        self.enclosure = Some(enclosure);
        self
    }

    /// Set the URL of a page for comments on the item (RSS `<comments>`).
    pub fn comments(mut self, comments: impl Into<String>) -> Self {
        self.comments = Some(comments.into());
        self
    }
}

/// A syndication feed.
///
/// Build a feed with [`Feed::new`] and the consuming setter methods, then
/// render it with [`Feed::render`] or serve it with [`Feed::response`].
#[derive(Clone, Debug)]
pub struct Feed {
    title: String,
    link: String,
    description: String,
    subtitle: Option<String>,
    self_link: Option<String>,
    base_url: Option<String>,
    language: Option<String>,
    author: Option<Author>,
    categories: Vec<String>,
    copyright: Option<String>,
    ttl: Option<u32>,
    id: Option<String>,
    stylesheet: Option<Stylesheet>,
    items: Vec<FeedItem>,
}

impl Feed {
    /// Create a feed with its title, HTML page link, and description.
    ///
    /// `link` points at the HTML page the feed describes; `description` is the
    /// RSS channel description (and the Atom subtitle unless
    /// [`Feed::subtitle`] overrides it).
    pub fn new(
        title: impl Into<String>,
        link: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            link: link.into(),
            description: description.into(),
            subtitle: None,
            self_link: None,
            base_url: None,
            language: None,
            author: None,
            categories: Vec::new(),
            copyright: None,
            ttl: None,
            id: None,
            stylesheet: None,
            items: Vec::new(),
        }
    }

    /// Set the base URL used to resolve relative links in the feed and its
    /// items.
    ///
    /// Use `settings.application.base_url` for consistent absolute URLs
    /// across the site. Links that already carry a scheme, and `mailto:` or
    /// other URI identifiers, are left untouched; `//host/path` references
    /// inherit the base URL's scheme.
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    /// Set the feed's own absolute URL (RSS `atom:link rel="self"`, Atom
    /// `<link rel="self">`).
    ///
    /// Recommended: feed readers use it to discover canonical feed URLs.
    pub fn self_link(mut self, self_link: impl Into<String>) -> Self {
        self.self_link = Some(self_link.into());
        self
    }

    /// Set the Atom subtitle.
    ///
    /// Atom has no channel description; without this the feed description is
    /// used for both formats.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Set the feed language as a BCP 47 language tag, such as `en` or `he`.
    ///
    /// RSS renders it as `<language>`; Atom renders it as `xml:lang`.
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// Set the feed-level author (Atom `<author>`).
    ///
    /// RSS 2.0 has no channel-level author element, so RSS output ignores it.
    pub fn author(mut self, author: Author) -> Self {
        self.author = Some(author);
        self
    }

    /// Add a feed-level category.
    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.categories.push(category.into());
        self
    }

    /// Add several feed-level categories.
    pub fn categories<I, S>(mut self, categories: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.categories
            .extend(categories.into_iter().map(Into::into));
        self
    }

    /// Set the copyright notice (RSS `<copyright>`, Atom `<rights>`).
    pub fn copyright(mut self, copyright: impl Into<String>) -> Self {
        self.copyright = Some(copyright.into());
        self
    }

    /// Set the RSS caching hint in minutes (RSS `<ttl>`).
    ///
    /// Atom has no equivalent and ignores it.
    pub fn ttl(mut self, ttl: u32) -> Self {
        self.ttl = Some(ttl);
        self
    }

    /// Set an explicit feed identifier.
    ///
    /// Used as the Atom feed `<id>`; defaults to the feed link.
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Attach an XML stylesheet processing instruction.
    pub fn stylesheet(mut self, stylesheet: Stylesheet) -> Self {
        self.stylesheet = Some(stylesheet);
        self
    }

    /// Append one item.
    pub fn item(mut self, item: FeedItem) -> Self {
        self.items.push(item);
        self
    }

    /// Append several items.
    ///
    /// Items are rendered in the order given; the feed does not sort or limit
    /// them.
    pub fn items<I>(mut self, items: I) -> Self
    where
        I: IntoIterator<Item = FeedItem>,
    {
        self.items.extend(items);
        self
    }

    /// The most recent timestamp across all items.
    ///
    /// Uses each item's updated timestamp when present and falls back to its
    /// publication timestamp; returns `None` for an empty or undated feed.
    pub fn latest_date(&self) -> Option<OffsetDateTime> {
        self.items
            .iter()
            .flat_map(|item| [item.updated, item.published])
            .flatten()
            .max()
    }

    /// Render the feed document in the given format.
    pub fn render(&self, format: FeedFormat) -> Result<String, FeedError> {
        match format {
            FeedFormat::Rss2 => Ok(self.rss_view().render()?),
            FeedFormat::Atom1 => Ok(self.atom_view().render()?),
        }
    }

    /// Render the feed into an HTTP response without request headers.
    ///
    /// Sets the format's content type, an `ETag`, and, when the feed has dated
    /// items, a `Last-Modified` header. Handlers that want conditional-request
    /// support should call [`Feed::respond`] with the request headers instead.
    /// Rendering failures are logged and return `500 Internal Server Error`.
    pub fn response(&self, format: FeedFormat) -> Response {
        self.respond(format, &HeaderMap::new())
    }

    /// Render the feed into an HTTP response that honors conditional requests.
    ///
    /// Behaves like [`Feed::response`] and additionally answers a matching
    /// `If-None-Match` or `If-Modified-Since` with `304 Not Modified` and an
    /// empty body. The feed body is still rendered before the validators are
    /// checked, so handlers that want to skip the work can compare
    /// `latest_date` themselves and use
    /// [`not_modified`](crate::http::cache::not_modified).
    pub fn respond(&self, format: FeedFormat, request_headers: &HeaderMap) -> Response {
        match self.render(format) {
            Ok(body) => {
                let mut validators = Validators::from(ETag::from_body(body.as_bytes()));
                if let Some(system_time) = self.latest_date().and_then(last_modified_time) {
                    validators = validators.with_last_modified(LastModified::new(system_time));
                }

                let mut response = cacheable(body, &validators, None, request_headers);
                if response.status() == StatusCode::OK {
                    response.headers_mut().insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static(format.content_type()),
                    );
                }
                response
            }
            Err(error) => {
                tracing::error!("feed render failed: {error}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        }
    }

    fn stylesheet_view(&self, base_url: Option<&str>) -> Option<StylesheetView> {
        self.stylesheet.as_ref().map(|stylesheet| StylesheetView {
            href: resolve_url(base_url, &stylesheet.href),
            mime_type: stylesheet.mime_type.clone(),
            media: stylesheet.media.clone(),
        })
    }

    fn rss_view(&self) -> RssView {
        let base_url = self.base_url.as_deref();
        let mut items = Vec::with_capacity(self.items.len());
        let mut has_dc_creator = false;

        for item in &self.items {
            let (author, dc_creator) = rss_author_parts(item.author.as_ref());
            if dc_creator.is_some() {
                has_dc_creator = true;
            }
            let link = resolve_url(base_url, &item.link);
            let guid = item
                .guid
                .as_deref()
                .map(|guid| resolve_url(base_url, guid))
                .unwrap_or_else(|| link.clone());
            let guid_is_permalink = item
                .guid_is_permalink
                .unwrap_or_else(|| item.guid.is_none() || guid == link);
            items.push(RssItemView {
                title: item.title.clone(),
                link,
                description: item.description_html.as_deref().map(xml_escape),
                author,
                dc_creator,
                pub_date: item.published.or(item.updated).map(format_rfc2822),
                guid,
                guid_is_permalink,
                enclosure: item.enclosure.as_ref().map(|enclosure| EnclosureView {
                    url: resolve_url(base_url, &enclosure.url),
                    length: enclosure.length,
                    mime_type: enclosure.mime_type.clone(),
                }),
                categories: item.categories.clone(),
                comments: item
                    .comments
                    .as_deref()
                    .map(|comments| resolve_url(base_url, comments)),
            });
        }

        RssView {
            title: self.title.clone(),
            link: resolve_url(base_url, &self.link),
            description: self.description.clone(),
            self_link: self
                .self_link
                .as_deref()
                .map(|url| resolve_url(base_url, url)),
            language: self.language.clone(),
            categories: self.categories.clone(),
            copyright: self.copyright.clone(),
            last_build_date: format_rfc2822(
                self.latest_date().unwrap_or_else(OffsetDateTime::now_utc),
            ),
            ttl: self.ttl,
            stylesheet: self.stylesheet_view(base_url),
            has_dc_creator,
            items,
        }
    }

    fn atom_view(&self) -> AtomView {
        let base_url = self.base_url.as_deref();
        let updated_instant = self.latest_date().unwrap_or_else(OffsetDateTime::now_utc);
        let link = resolve_url(base_url, &self.link);
        let id = self
            .id
            .as_deref()
            .map(|id| resolve_url(base_url, id))
            .unwrap_or_else(|| link.clone());
        let items = self
            .items
            .iter()
            .map(|item| {
                let link = resolve_url(base_url, &item.link);
                let id = item
                    .guid
                    .as_deref()
                    .map(|guid| resolve_url(base_url, guid))
                    .unwrap_or_else(|| link.clone());
                AtomEntryView {
                    title: item.title.clone(),
                    link,
                    id,
                    updated: format_rfc3339(
                        item.updated.or(item.published).unwrap_or(updated_instant),
                    ),
                    published: item.published.map(format_rfc3339),
                    summary: item.description_html.as_deref().map(xml_escape),
                    author: atom_author(item.author.as_ref(), base_url),
                    categories: item.categories.clone(),
                    enclosure: item.enclosure.as_ref().map(|enclosure| EnclosureView {
                        url: resolve_url(base_url, &enclosure.url),
                        length: enclosure.length,
                        mime_type: enclosure.mime_type.clone(),
                    }),
                }
            })
            .collect();

        AtomView {
            title: self.title.clone(),
            subtitle: Some(
                self.subtitle
                    .clone()
                    .unwrap_or_else(|| self.description.clone()),
            )
            .filter(|subtitle| !subtitle.is_empty()),
            link,
            self_link: self
                .self_link
                .as_deref()
                .map(|url| resolve_url(base_url, url)),
            id,
            updated: format_rfc3339(updated_instant),
            language: self.language.clone(),
            categories: self.categories.clone(),
            copyright: self.copyright.clone(),
            author: atom_author(self.author.as_ref(), base_url),
            stylesheet: self.stylesheet_view(base_url),
            items,
        }
    }
}

#[derive(Clone, Debug)]
struct StylesheetView {
    href: String,
    mime_type: String,
    media: Option<String>,
}

#[derive(Clone, Debug)]
struct EnclosureView {
    url: String,
    length: u64,
    mime_type: String,
}

#[derive(Clone, Debug)]
struct AtomAuthorView {
    name: String,
    email: Option<String>,
    uri: Option<String>,
}

#[derive(Template)]
#[template(path = "feed/rss.xml")]
struct RssView {
    title: String,
    link: String,
    description: String,
    self_link: Option<String>,
    language: Option<String>,
    categories: Vec<String>,
    copyright: Option<String>,
    last_build_date: String,
    ttl: Option<u32>,
    stylesheet: Option<StylesheetView>,
    has_dc_creator: bool,
    items: Vec<RssItemView>,
}

#[derive(Clone, Debug)]
struct RssItemView {
    title: String,
    link: String,
    description: Option<String>,
    author: Option<String>,
    dc_creator: Option<String>,
    pub_date: Option<String>,
    guid: String,
    guid_is_permalink: bool,
    enclosure: Option<EnclosureView>,
    categories: Vec<String>,
    comments: Option<String>,
}

#[derive(Template)]
#[template(path = "feed/atom.xml")]
struct AtomView {
    title: String,
    subtitle: Option<String>,
    link: String,
    self_link: Option<String>,
    id: String,
    updated: String,
    language: Option<String>,
    categories: Vec<String>,
    copyright: Option<String>,
    author: Option<AtomAuthorView>,
    stylesheet: Option<StylesheetView>,
    items: Vec<AtomEntryView>,
}

#[derive(Clone, Debug)]
struct AtomEntryView {
    title: String,
    link: String,
    id: String,
    updated: String,
    published: Option<String>,
    summary: Option<String>,
    author: Option<AtomAuthorView>,
    categories: Vec<String>,
    enclosure: Option<EnclosureView>,
}

fn midnight_utc(date: Date) -> OffsetDateTime {
    date.midnight().assume_utc()
}

fn format_rfc2822(datetime: OffsetDateTime) -> String {
    datetime.format(&Rfc2822).unwrap_or_default()
}

fn format_rfc3339(datetime: OffsetDateTime) -> String {
    datetime.format(&Rfc3339).unwrap_or_default()
}

fn last_modified_time(datetime: OffsetDateTime) -> Option<SystemTime> {
    let timestamp = datetime.unix_timestamp();
    if timestamp <= 0 {
        return None;
    }
    UNIX_EPOCH.checked_add(Duration::from_secs(timestamp as u64))
}

fn rss_author_parts(author: Option<&Author>) -> (Option<String>, Option<String>) {
    let Some(author) = author else {
        return (None, None);
    };
    let name = author
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let email = author
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match (name, email) {
        (Some(name), Some(email)) => (Some(format!("{email} ({name})")), None),
        (None, Some(email)) => (Some(email.to_owned()), None),
        (Some(name), None) => (None, Some(name.to_owned())),
        (None, None) => (None, None),
    }
}

fn atom_author(author: Option<&Author>, base_url: Option<&str>) -> Option<AtomAuthorView> {
    let author = author?;
    let clean = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let email = clean(&author.email);
    let name = clean(&author.name).or_else(|| email.clone())?;
    Some(AtomAuthorView {
        name,
        email,
        uri: clean(&author.link).map(|link| resolve_url(base_url, &link)),
    })
}

/// Escape text for inclusion in XML text nodes and attribute values.
///
/// Apostrophes are written as `&apos;` so HTML summaries keep the same entity
/// spelling they had before moving to this module.
fn xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn has_scheme(url: &str) -> bool {
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|ch| ch.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

/// Resolve a possibly relative URL against the feed's base URL.
///
/// Absolute URLs and URI identifiers (such as `mailto:`, `tag:`, or `urn:`)
/// are left untouched. Network-path references (`//host/path`) inherit the
/// base URL's scheme when available.
fn resolve_url(base_url: Option<&str>, url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let base = base_url
        .map(|base| base.trim_end_matches('/'))
        .filter(|base| !base.is_empty());
    if let Some(rest) = url.strip_prefix("//") {
        let Some(base) = base else {
            return url.to_owned();
        };
        let scheme = base
            .split_once("://")
            .map(|(scheme, _)| scheme)
            .filter(|scheme| matches!(*scheme, "http" | "https"))
            .unwrap_or("https");
        return format!("{scheme}://{rest}");
    }
    if has_scheme(url) {
        return url.to_owned();
    }
    let Some(base) = base else {
        return url.to_owned();
    };
    if url.starts_with('/') {
        format!("{base}{url}")
    } else {
        format!("{base}/{url}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;
    use time::Month;

    fn dated_item() -> FeedItem {
        FeedItem::new("Hello", "https://example.com/posts/hello/")
            .published(datetime!(2026-12-25 10:30:00 UTC))
            .description_html("<p>Hello &amp; welcome</p>")
    }

    #[test]
    fn rss_renders_channel_and_item_elements() {
        let feed = Feed::new("Example blog", "https://example.com/", "Posts from Example")
            .self_link("https://example.com/feed.rss")
            .language("en")
            .category("writing")
            .copyright("Example")
            .ttl(60)
            .item(dated_item().category("rust"));

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains(r#"<?xml version="1.0" encoding="utf-8"?>"#));
        assert!(rss.contains(r#"<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">"#));
        assert!(rss.contains("<title>Example blog</title>"));
        assert!(rss.contains("<link>https://example.com/</link>"));
        assert!(rss.contains("<description>Posts from Example</description>"));
        assert!(rss.contains(
            r#"<atom:link href="https://example.com/feed.rss" rel="self" type="application/rss+xml" />"#
        ));
        assert!(rss.contains("<language>en</language>"));
        assert!(rss.contains("<category>writing</category>"));
        assert!(rss.contains("<copyright>Example</copyright>"));
        assert!(rss.contains("<lastBuildDate>Fri, 25 Dec 2026 10:30:00 +0000</lastBuildDate>"));
        assert!(rss.contains("<ttl>60</ttl>"));
        assert!(rss.contains("<title>Hello</title>"));
        assert!(rss.contains("<link>https://example.com/posts/hello/</link>"));
        assert!(rss.contains("<pubDate>Fri, 25 Dec 2026 10:30:00 +0000</pubDate>"));
        assert!(rss.contains(r#"<guid isPermaLink="true">https://example.com/posts/hello/</guid>"#));
        assert!(rss.contains("<category>rust</category>"));
    }

    #[test]
    fn rss_escapes_titles_and_double_escapes_html_descriptions() {
        let summary = "<p>Hello &amp; bye</p>\n<p><a href=\"https://example.com/posts/hello/\">read more</a></p>";
        let feed = Feed::new("Example", "https://example.com/", "Desc").item(
            FeedItem::new("Hello & <world>", "https://example.com/posts/hello/")
                .description_html(summary),
        );

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains("<title>Hello &#38; &#60;world&#62;</title>"));
        assert!(rss.contains(
            "<description>&lt;p&gt;Hello &amp;amp; bye&lt;/p&gt;\n&lt;p&gt;&lt;a href=&quot;https://example.com/posts/hello/&quot;&gt;read more&lt;/a&gt;&lt;/p&gt;</description>"
        ));
    }

    #[test]
    fn rss_guid_defaults_and_permalink_flag() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").items(vec![
            FeedItem::new("Default", "https://example.com/default/"),
            FeedItem::new("Custom", "https://example.com/custom/")
                .guid("tag:example.com,2026:custom"),
            FeedItem::new("Explicit permalink", "https://example.com/permalink/")
                .guid("https://example.com/permalink/")
                .guid_is_permalink(true),
        ]);

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains(r#"<guid isPermaLink="true">https://example.com/default/</guid>"#));
        assert!(rss.contains(r#"<guid isPermaLink="false">tag:example.com,2026:custom</guid>"#));
        assert!(rss.contains(r#"<guid isPermaLink="true">https://example.com/permalink/</guid>"#));
    }

    #[test]
    fn rss_renders_authors_in_expected_forms() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").items(vec![
            FeedItem::new("Both", "https://example.com/both/")
                .author(Author::new("Me").email("me@example.com")),
            FeedItem::new("Email only", "https://example.com/email/")
                .author(Author::default().email("me@example.com")),
            FeedItem::new("Name only", "https://example.com/name/").author(Author::new("Me")),
        ]);

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains(r#"xmlns:dc="http://purl.org/dc/elements/1.1/""#));
        assert!(rss.contains("<author>me@example.com (Me)</author>"));
        assert!(rss.contains("<author>me@example.com</author>"));
        assert!(rss.contains("<dc:creator>Me</dc:creator>"));
    }

    #[test]
    fn rss_omits_dc_namespace_without_name_only_creator() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").item(
            FeedItem::new("Both", "https://example.com/both/")
                .author(Author::new("Me").email("me@example.com")),
        );

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(!rss.contains("xmlns:dc"));
        assert!(!rss.contains("<dc:creator>"));
    }

    #[test]
    fn rss_renders_enclosure_attributes() {
        let feed = Feed::new("Podcast", "https://example.com/", "Desc").item(
            FeedItem::new("Episode 1", "https://example.com/1/")
                .enclosure(Enclosure::new("https://example.com/1.mp3", "audio/mpeg").length(1234)),
        );

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains(
            r#"<enclosure url="https://example.com/1.mp3" length="1234" type="audio/mpeg" />"#
        ));
    }

    #[test]
    fn rss_enclosure_length_defaults_to_zero() {
        let feed = Feed::new("Podcast", "https://example.com/", "Desc").item(
            FeedItem::new("Episode 1", "https://example.com/1/")
                .enclosure(Enclosure::new("https://example.com/1.mp3", "audio/mpeg")),
        );

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains(
            r#"<enclosure url="https://example.com/1.mp3" length="0" type="audio/mpeg" />"#
        ));
    }

    #[test]
    fn rss_uses_updated_date_as_pubdate_fallback() {
        let feed = Feed::new("Release notes", "https://example.com/releases/", "Desc").item(
            FeedItem::new("1.2", "https://example.com/releases/1-2/")
                .updated(datetime!(2026-12-25 10:30:00 UTC)),
        );

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains("<pubDate>Fri, 25 Dec 2026 10:30:00 +0000</pubDate>"));
    }

    #[test]
    fn latest_date_uses_maximum_of_updated_and_published() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").items(vec![
            FeedItem::new("Newer published", "https://example.com/a/")
                .published(datetime!(2026-12-25 10:30:00 UTC)),
            FeedItem::new("Newer updated", "https://example.com/b/")
                .published(datetime!(2026-12-20 10:30:00 UTC))
                .updated(datetime!(2026-12-26 08:00:00 UTC)),
        ]);

        assert_eq!(feed.latest_date(), Some(datetime!(2026-12-26 08:00:00 UTC)));
        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");
        assert!(rss.contains("<lastBuildDate>Sat, 26 Dec 2026 08:00:00 +0000</lastBuildDate>"));
    }

    #[test]
    fn date_only_items_use_midnight_utc() {
        let date = Date::from_calendar_date(2026, Month::December, 31).expect("valid date");
        let feed = Feed::new("Release notes", "https://example.com/", "Desc")
            .item(FeedItem::new("1.2", "https://example.com/1-2/").published_date(date));

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains("<pubDate>Thu, 31 Dec 2026 00:00:00 +0000</pubDate>"));
        assert_eq!(feed.latest_date(), Some(datetime!(2026-12-31 00:00:00 UTC)));
    }

    #[test]
    fn empty_feed_renders_last_build_date() {
        let feed = Feed::new("Example", "https://example.com/", "Desc");

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains("<lastBuildDate>"));
        assert!(rss.contains("</lastBuildDate>"));
        assert!(!rss.contains("<item>"));
        assert_eq!(feed.latest_date(), None);
    }

    #[test]
    fn relative_urls_resolve_against_base_url() {
        let feed = Feed::new("Example", "/news/", "Desc")
            .base_url("https://example.com/")
            .self_link("/news/feed.rss")
            .item(
                FeedItem::new("Item", "/news/1/")
                    .guid("/news/1/")
                    .enclosure(Enclosure::new("/media/1.mp3", "audio/mpeg"))
                    .comments("/news/1/comments/"),
            )
            .item(
                FeedItem::new("External", "//cdn.example.com/news/2/")
                    .author(Author::new("Me").link("/about/")),
            )
            .item(FeedItem::new("Absolute", "https://other.example/3/"));

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");

        assert!(rss.contains("<link>https://example.com/news/</link>"));
        assert!(rss.contains(
            r#"<atom:link href="https://example.com/news/feed.rss" rel="self" type="application/rss+xml" />"#
        ));
        assert!(rss.contains("<link>https://example.com/news/1/</link>"));
        assert!(rss.contains(r#"<guid isPermaLink="true">https://example.com/news/1/</guid>"#));
        assert!(rss.contains(r#"<enclosure url="https://example.com/media/1.mp3""#));
        assert!(rss.contains("<comments>https://example.com/news/1/comments/</comments>"));
        assert!(rss.contains("<link>https://cdn.example.com/news/2/</link>"));
        assert!(rss.contains("<link>https://other.example/3/</link>"));
    }

    #[test]
    fn uri_identifiers_and_empty_strings_are_not_resolved() {
        assert_eq!(
            resolve_url(Some("https://example.com"), "mailto:me@example.com"),
            "mailto:me@example.com"
        );
        assert_eq!(
            resolve_url(Some("https://example.com"), "tag:example.com,2026:post"),
            "tag:example.com,2026:post"
        );
        assert_eq!(
            resolve_url(Some("https://example.com"), "urn:uuid:1234"),
            "urn:uuid:1234"
        );
        assert_eq!(resolve_url(Some("https://example.com"), ""), "");
        assert_eq!(resolve_url(None, "/news/"), "/news/");
        assert_eq!(
            resolve_url(Some("http://example.com/"), "//cdn.example.com/a"),
            "http://cdn.example.com/a"
        );
    }

    #[test]
    fn atom_renders_feed_and_entries() {
        let feed = Feed::new("Example blog", "https://example.com/", "Posts from Example")
            .subtitle("Short posts")
            .self_link("https://example.com/atom.xml")
            .language("he")
            .author(
                Author::new("Meir")
                    .email("me@example.com")
                    .link("https://example.com/about/"),
            )
            .category("writing")
            .id("tag:example.com,2026:feed")
            .item(
                FeedItem::new("Hello", "https://example.com/posts/hello/")
                    .published(datetime!(2026-12-25 10:30:00 UTC))
                    .updated(datetime!(2026-12-26 08:00:00 UTC))
                    .description_html("<p>Hello &amp; welcome</p>")
                    .author(Author::new("Meir").email("me@example.com"))
                    .category("rust")
                    .enclosure(Enclosure::new("https://example.com/1.mp3", "audio/mpeg").length(9)),
            );

        let atom = feed.render(FeedFormat::Atom1).expect("atom renders");

        assert!(atom.contains(r#"<feed xmlns="http://www.w3.org/2005/Atom" xml:lang="he">"#));
        assert!(atom.contains("<title>Example blog</title>"));
        assert!(atom.contains("<subtitle>Short posts</subtitle>"));
        assert!(atom
            .contains(r#"<link href="https://example.com/" rel="alternate" type="text/html" />"#));
        assert!(atom.contains(
            r#"<link href="https://example.com/atom.xml" rel="self" type="application/atom+xml" />"#
        ));
        assert!(atom.contains("<id>tag:example.com,2026:feed</id>"));
        assert!(atom.contains("<updated>2026-12-26T08:00:00Z</updated>"));
        assert!(atom.contains("<category term=\"writing\" />"));
        assert!(atom.contains("<name>Meir</name>"));
        assert!(atom.contains("<email>me@example.com</email>"));
        assert!(atom.contains("<uri>https://example.com/about/</uri>"));
        assert!(atom.contains("<title>Hello</title>"));
        assert!(atom.contains(
            r#"<link href="https://example.com/posts/hello/" rel="alternate" type="text/html" />"#
        ));
        assert!(atom.contains("<id>https://example.com/posts/hello/</id>"));
        assert!(atom.contains("<updated>2026-12-26T08:00:00Z</updated>"));
        assert!(atom.contains("<published>2026-12-25T10:30:00Z</published>"));
        assert!(atom.contains(
            "<summary type=\"html\">&lt;p&gt;Hello &amp;amp; welcome&lt;/p&gt;</summary>"
        ));
        assert!(atom.contains("<category term=\"rust\" />"));
        assert!(atom.contains(
            r#"<link href="https://example.com/1.mp3" rel="enclosure" type="audio/mpeg" length="9" />"#
        ));
    }

    #[test]
    fn atom_entry_updated_falls_back_to_feed_update() {
        let feed = Feed::new("Example", "https://example.com/", "Desc")
            .item(FeedItem::new("Undated", "https://example.com/undated/"));

        let atom = feed.render(FeedFormat::Atom1).expect("atom renders");

        let updated_count = atom.matches("<updated>").count();
        assert_eq!(updated_count, 2);
        assert!(!atom.contains("<published>"));
    }

    #[test]
    fn atom_omits_subtitle_when_description_empty() {
        let feed = Feed::new("Example", "https://example.com/", "");

        let atom = feed.render(FeedFormat::Atom1).expect("atom renders");

        assert!(!atom.contains("<subtitle>"));
    }

    #[test]
    fn atom_author_name_falls_back_to_email() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").item(
            FeedItem::new("Hello", "https://example.com/hello/")
                .author(Author::default().email("me@example.com")),
        );

        let atom = feed.render(FeedFormat::Atom1).expect("atom renders");

        assert!(atom.contains("<name>me@example.com</name>"));
    }

    #[test]
    fn stylesheet_processing_instruction_precedes_root_element() {
        let feed = Feed::new("Example", "https://example.com/", "Desc")
            .base_url("https://example.com")
            .stylesheet(Stylesheet::new("/feed.xsl").media("print"));

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");
        let atom = feed.render(FeedFormat::Atom1).expect("atom renders");

        let instruction = r#"<?xml-stylesheet href="https://example.com/feed.xsl" type="text/xsl" media="print"?>"#;
        assert!(rss.contains(instruction));
        assert!(rss.find(instruction) < rss.find("<rss "));
        assert!(atom.contains(instruction));
        assert!(atom.find(instruction) < atom.find("<feed "));
    }

    #[test]
    fn rss_ttl_and_atom_do_not_share_ttl() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").ttl(30);

        let rss = feed.render(FeedFormat::Rss2).expect("rss renders");
        let atom = feed.render(FeedFormat::Atom1).expect("atom renders");

        assert!(rss.contains("<ttl>30</ttl>"));
        assert!(!atom.contains("<ttl>"));
    }

    #[test]
    fn response_sets_content_type_and_last_modified() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").item(dated_item());

        let rss_response = feed.response(FeedFormat::Rss2);
        assert_eq!(rss_response.status(), StatusCode::OK);
        assert_eq!(
            rss_response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/rss+xml; charset=utf-8")
        );
        let last_modified = rss_response
            .headers()
            .get(header::LAST_MODIFIED)
            .and_then(|value| value.to_str().ok())
            .expect("last-modified header is set");
        assert_eq!(last_modified, "Fri, 25 Dec 2026 10:30:00 GMT");

        let atom_response = feed.response(FeedFormat::Atom1);
        assert_eq!(
            atom_response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/atom+xml; charset=utf-8")
        );
        assert!(atom_response.headers().contains_key(header::LAST_MODIFIED));
    }

    #[test]
    fn undated_feed_response_omits_last_modified() {
        let feed = Feed::new("Example", "https://example.com/", "Desc");

        let response = feed.response(FeedFormat::Rss2);

        assert_eq!(response.status(), StatusCode::OK);
        assert!(!response.headers().contains_key(header::LAST_MODIFIED));
    }

    #[test]
    fn response_sets_a_quoted_etag() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").item(dated_item());

        let response = feed.response(FeedFormat::Rss2);
        let etag = response
            .headers()
            .get(header::ETAG)
            .and_then(|value| value.to_str().ok())
            .expect("etag header is set");

        assert!(etag.starts_with('"') && etag.ends_with('"'));
        assert_eq!(etag.len(), 66);
    }

    #[test]
    fn respond_honors_if_none_match_and_if_modified_since() {
        let feed = Feed::new("Example", "https://example.com/", "Desc").item(dated_item());
        let etag = feed
            .response(FeedFormat::Rss2)
            .headers()
            .get(header::ETAG)
            .cloned()
            .expect("etag header is set");

        let mut headers = HeaderMap::new();
        headers.insert(header::IF_NONE_MATCH, etag);
        let response = feed.respond(FeedFormat::Rss2, &headers);
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
        assert!(!response.headers().contains_key(header::CONTENT_TYPE));

        let mut headers = HeaderMap::new();
        headers.insert(
            header::IF_MODIFIED_SINCE,
            HeaderValue::from_static("Fri, 25 Dec 2026 10:30:00 GMT"),
        );
        let response = feed.respond(FeedFormat::Rss2, &headers);
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);

        let mut headers = HeaderMap::new();
        headers.insert(header::IF_NONE_MATCH, HeaderValue::from_static("\"other\""));
        let response = feed.respond(FeedFormat::Rss2, &headers);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok()),
            Some("application/rss+xml; charset=utf-8")
        );
    }

    #[test]
    fn content_types_match_formats() {
        assert_eq!(
            FeedFormat::Rss2.content_type(),
            "application/rss+xml; charset=utf-8"
        );
        assert_eq!(
            FeedFormat::Atom1.content_type(),
            "application/atom+xml; charset=utf-8"
        );
    }
}
