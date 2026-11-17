# Admin lists

Admin list pages are paginated, and the framework controls the page size. There
is deliberately no way for a client to request every row or to choose a larger
page: admin URLs are not a bulk-export mechanism.

`lahak-admin` parses the list state, validates it and renders the pagination
controls. It does not touch a database. Modules translate the list request into
their own data-source calls.

## Configure the page size

Every `AdminCrudModule` has a `LIST` constant. The default page size is 100
rows. Modules can override it:

```rust,ignore
use lahak_admin::admin::list::AdminListConfig;

const POST_LIST: AdminListConfig = AdminListConfig::new().per_page(20);

#[async_trait::async_trait]
impl AdminCrudModule for PostAdmin {
    const META: &'static AdminMeta = &POST_META;
    const LIST: AdminListConfig = POST_LIST;

    // ...
}
```

The effective page size is clamped to `1..=1000`. Configuration of `0` falls
back to a page size of one rather than to an unbounded listing.

## Return a page of rows

`get_list` returns rows for the requested page and the total number of matching
rows:

```rust,ignore
use axum::extract::Request;
use lahak_admin::admin::list::{ListPage, ListQuery};
use lahak_admin::admin::errors::AdminError;
use lahak_core::state::AppState;

async fn get_list(
    state: &AppState,
    query: &ListQuery,
    _request: &Request,
) -> Result<ListPage, AdminError> {
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts")
        .fetch_one(&state.db_pool)
        .await
        .map_err(AdminError::internal)?;
    let total = usize::try_from(total).unwrap_or(usize::MAX);

    // Count first, then clamp the offset. A hostile `?page=` value must not
    // turn into an enormous backend scan.
    let offset = query.offset().min(total);
    if offset >= total {
        return Ok(ListPage::new(Vec::new(), total));
    }

    let rows = sqlx::query_as::<_, PostRow>(
        "SELECT id, title, status
         FROM posts
         ORDER BY title, id
         LIMIT $1 OFFSET $2",
    )
    .bind(query.per_page as i64)
    .bind(i64::try_from(offset).unwrap_or(i64::MAX))
    .fetch_all(&state.db_pool)
    .await
    .map_err(AdminError::internal)?
    .into_iter()
    .map(|row| serde_json::to_value(row).unwrap())
    .collect();

    Ok(ListPage::new(rows, total))
}
```

`ListQuery` contains only storage-neutral values:

```rust,ignore
pub struct ListQuery {
    pub page: usize,      // 1-based
    pub per_page: usize,  // always >= 1
}
```

`ListQuery::offset()` uses saturating arithmetic. Modules are responsible for
counting first and clamping the offset before fetching rows.

Non-SQL modules use exactly the same contract. For example, an in-memory module
can filter or slice its own collection and return the matching total.

## Request behavior

Only `?page=N` affects list pagination. Other parameters are ignored:

- `?all=1` does not show every row;
- `?per_page=...` cannot change the page size;
- invalid, zero, or non-numeric page values fall back to page 1.

If the requested page is past the last page, the admin redirects to the last
page. For an empty result, page 1 is shown with an empty-state row.

`Request` remains available to module implementations for request-specific
scoping, such as tenant or permission checks.

## Presentation

The list template renders:

- the requested rows;
- an empty-state row when there are no matches;
- “Showing X–Y of Z”;
- previous/next links and a bounded set of page numbers with ellipses;
- translations through the admin catalog.

The following admin message IDs provide the labels:

| Message ID | Purpose |
| --- | --- |
| `no-items` | Empty list |
| `showing-items` | Range summary |
| `pagination` | Pagination navigation label |
| `previous` | Previous-page link |
| `next` | Next-page link |

## Migrating a module

Before this change, `get_list` returned every row:

```rust,ignore
async fn get_list(
    state: &AppState,
    request: &Request,
) -> Result<Vec<serde_json::Value>, AdminError>
```

It now receives a `ListQuery` and returns a `ListPage`:

```rust,ignore
async fn get_list(
    state: &AppState,
    query: &ListQuery,
    request: &Request,
) -> Result<ListPage, AdminError>
```

Existing handlers should add a count query, apply `LIMIT`/`OFFSET`, and return
the matching total. Add a unique tie-breaker to the ordering (usually the
primary key) so rows cannot move between pages when sort values are equal.
