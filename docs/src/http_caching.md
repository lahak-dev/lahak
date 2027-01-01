# HTTP caching

Lahak's `http::cache` module implements the response side of HTTP conditional
requests: `ETag` and `Last-Modified` validators, `304 Not Modified` handling,
and a small builder for `Cache-Control`. It is available by default as
`lahak::http::cache` (and `lahak::core::http::cache` from `lahak-core`); there
is no feature flag.

This is **HTTP caching**, not a server-side data cache. Nothing is stored by
Lahak: your handler still renders the response, and the browser or reverse
proxy decides whether to reuse the body it already has. Server-side caches
(Redis, an in-process LRU, and so on) stay in the application, where the
invalidation rules live.

## Quick start

```rust
use lahak::axum::http::HeaderMap;
use lahak::axum::response::Response;
use lahak::http::cache::{cacheable, CacheControl, ETag, LastModified, Validators};
use std::time::SystemTime;

fn article(headers: HeaderMap, body: String, updated: SystemTime) -> Response {
    let validators = Validators::from(ETag::from_body(body.as_bytes()))
        .with_last_modified(LastModified::new(updated));

    cacheable(
        body,
        &validators,
        Some(&CacheControl::public().max_age(60)),
        &headers,
    )
}
```

`cacheable` returns an empty `304 Not Modified` with the validators and
`Cache-Control` when the request still matches, and a `200 OK` with the body
and the same headers otherwise.

Handlers that want to skip building the body entirely can use `not_modified`
with the request headers and their own validators:

```rust
use lahak::axum::http::HeaderMap;
use lahak::axum::response::Response;
use lahak::http::cache::{not_modified, ETag, LastModified, Validators};

fn cached_page(headers: &HeaderMap, updated: std::time::SystemTime) -> Option<Response> {
    let validators = Validators::from(ETag::weak("page"))
        .with_last_modified(LastModified::new(updated));
    not_modified(headers, &validators)
}
```

## Validators

| Type | Header | Notes |
| --- | --- | --- |
| `ETag` | `ETag` | `ETag::from_body` derives a strong SHA-256 tag from response bytes. `ETag::strong` and `ETag::weak` take an opaque value you derive yourself. Tags are always rendered quoted; characters outside the RFC 9110 `etagc` set are percent-encoded. |
| `LastModified` | `Last-Modified` | Wraps a `SystemTime` or `time::OffsetDateTime`. Pre-epoch times clamp to the epoch and times after year 9999 clamp to the last representable second. |
| `Validators` | both | Builder passed to `cacheable`/`not_modified`; also exposes `is_not_modified(&HeaderMap)`. |

## Conditional request precedence

The helpers follow RFC 9110:

- `If-None-Match` takes precedence over `If-Modified-Since`. When the request
  carries `If-None-Match`, the date header is ignored even if none of the tags
  match.
- `If-None-Match` supports comma-separated lists, the `*` form, and weak
  comparison (`W/"tag"` matches `"tag"`). Malformed values are ignored rather
  than treated as errors.
- `If-Modified-Since` answers `304` when the response's `Last-Modified` is
  earlier than or equal to the supplied date.
- Requests without conditional headers always receive the full response.

These helpers are for safe methods (`GET` and `HEAD`). Do not use them for
`PUT`, `PATCH`, or `DELETE`; `If-None-Match` has a different meaning for unsafe
methods.

## Cache-Control

`CacheControl` covers the directives applications commonly need:

```rust
use lahak::http::cache::CacheControl;

let policy = CacheControl::public()
    .max_age(3600)
    .stale_while_revalidate(60)
    .must_revalidate();
assert_eq!(
    policy.to_string(),
    "public, max-age=3600, must-revalidate, stale-while-revalidate=60"
);

let private = CacheControl::private().no_cache().no_store();
```

Start with `CacheControl::public()` for shareable responses or
`CacheControl::private()` for responses scoped to one user. Use `no_store` for
anything that depends on a session, a user, or a CSRF token. The builder does
not invent a default policy for you: pass `None` or an empty `CacheControl` and
no `Cache-Control` header is emitted.

## Vary and representation metadata

`cacheable` does not set `Content-Type`, `Vary`, or other representation
headers. Add those yourself, and only to the `200` response when they describe
the body. Set `Vary` for negotiated responses — `Accept-Encoding` for
compressed assets, `Accept-Language` for localized pages — so caches key on the
right request headers.

## Built-in integrations

- **Feeds.** `Feed::response(format)` sets `Content-Type`, an `ETag`, and
  `Last-Modified` when dated items exist. `Feed::respond(format, &headers)`
  additionally answers matching conditional requests with `304`.
- **Static assets.** Embedded assets served by `lahak-core` send a quoted
  `ETag`, honor `If-None-Match` and `If-Modified-Since`, and keep
  `Vary: Accept-Encoding` on both `200` and `304` responses.

## What is not included

Lahak does not ship a response-caching middleware, a page cache, per-view cache
decorators, or a `CACHES`-style backend abstraction. Those require an
invalidation model that only the application knows. Use the application's own
data layer or an explicit cache crate when you need server-side caching.
