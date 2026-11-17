# Admin lists

Admin list pages are paginated and sortable, and the framework controls the
page size. There is deliberately no way for a client to request every row or to
choose a larger page: admin URLs are not a bulk-export mechanism.

`lahak-admin` parses the list state, validates it and renders the list controls.
It does not touch a database. Modules translate the list request into their own
data-source calls.

## Configure the page size and ordering

Every `AdminCrudModule` has a `LIST` constant. The default page size is 100
rows. Modules can override it and declare which columns may be sorted:

```rust,ignore
use lahak_admin::admin::list::AdminListConfig;

const POST_LIST: AdminListConfig = AdminListConfig::new()
    .per_page(20)
    .sortable(&["title", "created_at"])
    .default_ordering(&["-created_at", "id"]);

#[async_trait::async_trait]
impl AdminCrudModule for PostAdmin {
    const META: &'static AdminMeta = &POST_META;
    const LIST: AdminListConfig = POST_LIST;

    // ...
}
```

The effective page size is clamped to `1..=1000`. Configuration of `0` falls
back to a page size of one rather than to an unbounded listing.

`default_ordering` is used when the request has no valid `sort` parameter.
Prefix a column with `-` for descending order. Include a unique tie-breaker
(usually the primary key) so rows cannot move between pages when sort values are
equal.

An explicit sort must name a column from `sortable_columns`; unknown columns are
ignored and fall back to the default ordering. Only declared columns render as
sort links. Columns that describe state, such as booleans or statuses, are often
better exposed as filters than as sort keys. Sorting always resets to page 1.

## Return a page of rows

`get_list` returns rows for the requested page and the total number of matching
rows:

```rust,ignore
use axum::extract::Request;
use lahak_admin::admin::list::{ListOrder, ListPage, ListQuery};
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

    let mut builder =
        sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT id, title, status FROM posts");
    builder
        .push(" ORDER BY ")
        .push(order_by(&query.ordering));
    builder.push(" LIMIT ").push_bind(query.per_page as i64);
    builder
        .push(" OFFSET ")
        .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));

    let rows = builder
        .build_query_as::<PostRow>()
        .fetch_all(&state.db_pool)
        .await
        .map_err(AdminError::internal)?
        .into_iter()
        .map(|row| serde_json::to_value(row).unwrap())
        .collect();

    Ok(ListPage::new(rows, total))
}

fn order_by(ordering: &[ListOrder]) -> String {
    let mut clauses = Vec::new();
    for order in ordering {
        let column = match order.column.as_str() {
            "title" => "title",
            "status" => "status",
            "created_at" => "created_at",
            _ => continue,
        };
        let direction = if order.descending { "DESC" } else { "ASC" };
        clauses.push(format!("{column} {direction}"));
    }
    clauses.push("id ASC".to_owned());
    clauses.join(", ")
}
```

`ListQuery` contains only storage-neutral values:

```rust,ignore
pub struct ListQuery {
    pub page: usize,                  // 1-based
    pub per_page: usize,              // always >= 1
    pub ordering: Vec<ListOrder>,     // validated columns and directions
}

pub struct ListOrder {
    pub column: String,
    pub descending: bool,
}
```

`ListQuery::offset()` uses saturating arithmetic. Modules are responsible for
counting first and clamping the offset before fetching rows. The ordering map
is supplied by the module; `lahak-admin` never sees SQL column names.

Non-SQL modules use exactly the same contract. For example, an in-memory module
can sort, filter or slice its own collection and return the matching total.

## Request behavior

The list parameters are:

| Parameter | Meaning |
| --- | --- |
| `page=N` | Requested page; invalid or zero values fall back to page 1 |
| `sort=column` | Sort by a declared sortable column |
| `dir=asc\|desc` | Sort direction; defaults to ascending |
| `all=1` | Ignored |
| `per_page=...` | Ignored |

If the requested page is past the last page, the admin redirects to the last
page. For an empty result, page 1 is shown with an empty-state row.

`Request` remains available to module implementations for request-specific
scoping, such as tenant or permission checks.

## Presentation

The list template renders:

- the requested rows;
- an empty-state row when there are no matches;
- “Showing X–Y of Z”;
- sortable column headers with `aria-sort` and a direction indicator;
- previous/next links and a bounded set of page numbers with ellipses;
- translations through the admin catalog.

Pagination links preserve the selected ordering, and sort links reset to page
1. The following admin message IDs provide the labels:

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

Existing handlers should add a count query, apply `LIMIT`/`OFFSET`, map
`query.ordering` to their own ordering mechanism, and return the matching total.
Add a unique tie-breaker to the ordering (usually the primary key) so rows
cannot move between pages when sort values are equal.
