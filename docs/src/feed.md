# Feeds

Lahak can render [RSS 2.0](https://www.rssboard.org/rss-specification) and
[Atom 1.0](https://datatracker.ietf.org/doc/html/rfc4287) feeds through the
`lahak::feed` module. The module is available by default; there is no feature
flag or extra crate to enable.

Feeds are content-model agnostic. Lahak does not define posts, tags, or any
other content tables, and the feed module does not query the database: your
application selects the rows with its own SQL, maps them to `FeedItem` values,
and returns `Feed::respond` (or `Feed::response` without conditional-request
handling). The library owns the parts that are the same for every site — XML
escaping, date formats, absolute URLs, self links, GUID defaults, and response
headers.

## Building a feed

```rust
use lahak::axum::extract::State;
use lahak::axum::http::HeaderMap;
use lahak::axum::response::Response;
use lahak::core::state::AppState;
use lahak::feed::{Feed, FeedFormat, FeedItem};

pub async fn release_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let base = state.settings.application.base_url.trim_end_matches('/');

    // Your own query: select the rows, order them, and cap the count.
    let rows = load_releases(&state.db_pool).await?; // Vec<(title, slug, published_at)>

    let items = rows.into_iter().map(|(title, slug, published_at)| {
        FeedItem::new(title, format!("{base}/releases/{slug}/"))
            .published(published_at)
    });

    Feed::new(
        "Example releases",
        format!("{base}/releases/"),
        "New releases from Example",
    )
    .self_link(format!("{base}/releases/feed.rss"))
    .language("en")
    .items(items)
    .respond(FeedFormat::Rss2, &headers)
}
```

Register the route like any other handler:

```rust
Router::<AppState>::new().route("/releases/feed.rss", get(release_feed))
```

To offer Atom as well, call `respond(FeedFormat::Atom1, &headers)` from a second
route and give it its own `self_link`. The same `Feed` value renders both
formats. Use `Feed::response(format)` when a handler does not need to answer
conditional requests.

## Feed items

`FeedItem::new(title, link)` only requires a title and a link. The chainable
setters add the rest:

| Method | Purpose |
| --- | --- |
| `guid(id)` | Stable item identifier. Defaults to the link; set it when a URL may change so feed readers keep recognizing existing items. |
| `guid_is_permalink(bool)` | RSS `isPermaLink` attribute. Defaults to `true` when the GUID is the link and `false` for a custom GUID. |
| `published(OffsetDateTime)` | Publication timestamp. |
| `published_date(Date)` | Publication day, interpreted as midnight UTC. |
| `updated(OffsetDateTime)` / `updated_date(Date)` | Last-updated timestamp. Atom renders `<updated>`; RSS uses it for `<pubDate>` when no publication timestamp is set. |
| `description_html(html)` | Summary as HTML. The renderer XML-escapes it so readers decode markup back (double-escaping, as in Django's feed framework). |
| `author(Author)` | Item author. |
| `category(name)` / `categories(iter)` | Item categories or tags. |
| `enclosure(Enclosure)` | Media attachment for podcasts or downloads. |
| `comments(url)` | RSS `<comments>` URL. |

`Feed::new(title, link, description)` takes the feed title, the HTML page it
describes, and a description. Feed-level setters cover `self_link`,
`language`, `author`, `category`/`categories`, `copyright`, `ttl` (RSS only),
`id` (Atom feed ID, defaults to the link), `subtitle` (Atom, defaults to the
description), `stylesheet`, and `base_url`.

The library does not sort or limit items: ordering and item counts are
application policy, so slice the query as appropriate (recent items first is
conventional).

## URLs and `base_url`

Links may be absolute or relative. Set `Feed::base_url` to
`settings.application.base_url` and leading-slash, relative, and network-path
(`//host/path`) URLs are resolved against it; URLs that already carry a scheme
and URI identifiers such as `mailto:`, `tag:`, or `urn:` are left untouched.
The deploy checks already require `application.base_url` to be HTTPS in
production, so feed links are absolute and correct without extra
configuration.

Enclosure URLs are resolved the same way.

## Escaping and HTML

Titles and other text fields are XML-escaped by the renderer. Item summaries
are HTML: pass raw markup to `description_html` and the renderer escapes it so
the feed document stays well-formed while readers decode the original HTML.
Do not pre-escape summaries yourself.

## Formats, headers, and caching

`FeedFormat::Rss2` serves `application/rss+xml; charset=utf-8` and
`FeedFormat::Atom1` serves `application/atom+xml; charset=utf-8`. RSS timestamps
are RFC 2822 and `<lastBuildDate>` is the newest item timestamp (falling back
to now for an empty feed). Atom timestamps are RFC 3339 and the feed `<updated>`
uses the same newest timestamps.

Every rendered feed response carries a strong `ETag` derived from the document
bytes, and when the feed has dated items it also sets `Last-Modified`.
`Feed::respond(format, &headers)` answers a matching `If-None-Match` or
`If-Modified-Since` with `304 Not Modified` and an empty body. `Feed::response`
sets the same headers but does not inspect request headers. See
[HTTP caching](http_caching.md) for the validator rules and `Cache-Control`
helpers.

## Discovery link

Feed readers discover a feed from the HTML page's `<head>`. Add a line to the
layout template:

```html
<link rel="alternate" type="application/rss+xml"
      title="{{ meta.site_name }}" href="{{ head.rss_url }}">
```

Where each page points (site feed, section feed, tag feed) is application
policy. Localized sites can build the URL with the language prefix used by
their routes.

## Custom formats

Feeds that extend RSS or Atom with vendor namespaces — Apple Podcasts
(`itunes:`), Media RSS, GeoRSS, or a custom XML shape — are not modeled by the
feed module. Those sites can render their own Askama template for the feed and
keep using `FeedItem`-style queries; Lahak re-exports `askama`, and templates
live wherever the application puts them.

## In Django terms

The feed module is the equivalent of `django.utils.feedgenerator` (the
serializer) plus the response plumbing of `django.contrib.syndication`: it
does not provide a high-level `Feed` base class with per-field hooks because
Rust applications already supply the item values explicitly. There is
deliberately no database model, migration, or contrib-app registration.
