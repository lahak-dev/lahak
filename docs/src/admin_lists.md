# Admin lists

Admin list pages are paginated, and the framework controls the page size.
Sorting, filters, date hierarchy and search are opt-in. There is deliberately no
way for a client to request every row or to choose a larger page: admin URLs are
not a bulk-export mechanism.

`lahak-admin` parses the list state, validates it and renders the list controls.
It does not touch a database. Modules translate the list request into their own
data-source calls.

Sorting, filters, date hierarchy and search are opt-in. Unset features are not
rendered, their hooks are not called, and their query parameters are ignored.
Pagination is always enabled; only the page size is configurable.

## Configure the page size and ordering

Every `AdminCrudModule` has a `LIST` constant. The default page size is 100
rows. Modules can override it and declare which columns may be sorted:

```rust,ignore
use lahak_admin::admin::list::AdminListConfig;

const POST_LIST: AdminListConfig = AdminListConfig::new()
    .per_page(20)
    .sortable(&["title", "created_at"])
    .default_ordering(&["-created_at", "id"])
    .search(&["title", "content"]);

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
    pub page: usize,                      // 1-based
    pub per_page: usize,                  // always >= 1
    pub ordering: Vec<ListOrder>,         // validated columns and directions
    pub filters: Vec<ListFilterValue>,    // validated key/value selections
    pub date: Option<DateSelection>,      // selected date hierarchy bucket
    pub search: Option<String>,           // trimmed search term
}

pub struct ListOrder {
    pub column: String,
    pub descending: bool,
}

pub struct ListFilterValue {
    pub key: String,
    pub value: String,
}
```

`ListQuery::offset()` uses saturating arithmetic. Modules are responsible for
counting first and clamping the offset before fetching rows. The ordering map
is supplied by the module; `lahak-admin` never sees SQL column names.

Non-SQL modules use exactly the same contract. For example, an in-memory module
can sort, filter or slice its own collection and return the matching total.

## Filters

Filters are single-select. Declare them alongside the list configuration:

```rust,ignore
use lahak_admin::admin::list::{AdminFilterChoice, AdminListFilter};

const USER_LIST: AdminListConfig = AdminListConfig::new()
    .filters(&[
        AdminListFilter::boolean("is_active"),
        AdminListFilter::choices("language", &[
            AdminFilterChoice::new("en", "english"),
            AdminFilterChoice::new("he", "hebrew"),
        ]),
        AdminListFilter::dynamic("group").title("Group"),
    ]);
```

- `boolean` renders All / Yes / No.
- `choices` renders the declared static options.
- `dynamic` asks the module for its options.
- Set an explicit title with `.title("FluentMessageId")` when the key does not
  match a translated column/message ID.

Requests use one value per key:

```text
?filter.is_active=false
?filter.group=<group-id>
```

Unknown keys and values that are not in the resolved options are ignored.
Filtering resets to page 1. Sorting and pagination links preserve active
filters, and the filter form preserves the current sort through hidden inputs.

### Dynamic filter options

Dynamic filters supply their options through the module:

```rust,ignore
use axum::http::request::Parts;
use lahak_admin::admin::list::{AdminListFilter, FilterOption};

async fn get_list_filter_options(
    state: &AppState,
    filter: &'static AdminListFilter,
    _request: &Parts,
) -> Result<Vec<FilterOption>, AdminError> {
    match filter.key {
        "group" => Ok(
            sqlx::query_as::<_, (uuid::Uuid, String)>(
                "SELECT id, name FROM lahak_groups ORDER BY name",
            )
            .fetch_all(&state.db_pool)
            .await
            .map_err(AdminError::internal)?
            .into_iter()
            .map(|(id, name)| FilterOption::text(id.to_string(), name))
            .collect(),
        ),
        _ => Ok(Vec::new()),
    }
}
```

`FilterOption::text` supplies a display-ready label such as a group or tag
name. `FilterOption::message` supplies a Fluent message ID instead.
`FilterOption::with_count` is optional and renders a count next to the label.
A dynamic filter that returns no options is omitted from the page.

The request `Parts` are available for request-aware option loading, such as
tenant or permission scoping. They are metadata only; the filter values still
come from `ListQuery`.

### Apply filters in `get_list`

The framework validates the selected values; the module still maps them to its
own data source and binds them as parameters:

```rust,ignore
if let Some(value) = query.filter("is_active") {
    let value: bool = value.parse().map_err(AdminError::bad_request)?;
    builder.push(" AND is_active = ").push_bind(value);
}
if let Some(group_id) = query.filter("group") {
    let group_id: uuid::Uuid = group_id.parse().map_err(AdminError::bad_request)?;
    builder.push(
        " AND EXISTS (SELECT 1 FROM lahak_users_groups ug \
         WHERE ug.user_id = lahak_users.id AND ug.group_id = ",
    )
    .push_bind(group_id)
    .push(")");
}
```

Apply the same predicates to the count and row queries.

## Search

Declare the fields a module considers searchable:

```rust,ignore
const POST_LIST: AdminListConfig = AdminListConfig::new()
    .search(&["title", "content"]);
```

The box submits `?q=term`. The term is trimmed and limited to 200 characters.
Search is ignored when the module declares no searchable columns. Searching
resets to page 1.

The framework only passes the term; the module applies it to its own data
source. For example:

```rust,ignore
if let Some(search) = query.search.as_deref() {
    // Escape %, _ and \ first, then wrap the escaped term in %...%.
    let escaped = search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let pattern = format!("%{escaped}%");
    builder
        .push(" AND (title ILIKE ")
        .push_bind(&pattern)
        .push(" OR content ILIKE ")
        .push_bind(&pattern)
        .push(")");
}
```

Apply the search predicate to both the count and row queries. If using
`LIKE`/`ILIKE`, escape `%`, `_` and `\` in user input to treat them literally.

The search box preserves the current sort, filters and date selection. The
filter form and all list links preserve the active search.

When the list is filtered, the search toolbar shows a Django-style summary such
as “1 result (3 total)”, where the total is a link that clears the search,
filters and date selection. Supply the unfiltered count from `get_list`:

```rust,ignore
let full_total = if query.filters.is_empty() && query.date.is_none() && query.search.is_none() {
    total
} else {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts")
        .fetch_one(&state.db_pool)
        .await
        .map_err(AdminError::internal)?;
    usize::try_from(count).unwrap_or(usize::MAX)
};

Ok(ListPage::new(rows, total).with_full_total(full_total))
```

An unfiltered list already has the full count, so skip the extra query when
`query.filters`, `query.date` and `query.search` are all empty. Modules that do
not call `with_full_total` simply omit the summary. Because the summary lives in
the search toolbar, it is only rendered when the module declares searchable
columns.

## Date hierarchy

A date hierarchy adds a calendar drill-down above the list:

```rust,ignore
const POST_LIST: AdminListConfig = AdminListConfig::new()
    .date_hierarchy("created_at");
```

The selected date is sent as `?date=YYYY`, `?date=YYYY-MM`, or
`?date=YYYY-MM-DD`. Invalid values are ignored. Selecting a date resets to page
1, and sorting, filtering and pagination links preserve the selection.

The module supplies the buckets:

```rust,ignore
use axum::http::request::Parts;
use lahak_admin::admin::list::{
    DateBucket, DateHierarchyOptions, DateSelection,
};

async fn get_date_hierarchy(
    state: &AppState,
    _field: &'static str,
    selection: Option<&DateSelection>,
    _request: &Parts,
) -> Result<DateHierarchyOptions, AdminError> {
    // Return years when there is no selection, months when a year is
    // selected, and days when a month is selected.
    Ok(DateHierarchyOptions {
        years: vec![
            DateBucket::new(DateSelection::year(2024), "2024"),
            DateBucket::new(DateSelection::year(2023), "2023"),
        ],
        ..DateHierarchyOptions::default()
    })
}
```

`DateBucket::with_count` is optional. `selection` is provided so the module can
load only the next level. The module also applies the selected range in
`get_list` with `apply_date_filter`:

```rust,ignore
use lahak_admin::admin::list::apply_date_filter;

apply_date_filter(&mut builder, "created_at", query.date.as_ref())?;
```

`apply_date_filter` adds an `AND` clause for the half-open `[start, end)` range,
so call it after the query's initial `WHERE` condition. The column must be a
trusted SQL identifier chosen by the module. For non-SQL data sources,
`DateSelection::bounds` returns the same `[start, end)` date range.

The framework renders the year/month/day rows, marks the selected path with
`aria-current`, and provides an “All dates” link. Date options are entirely
module-controlled; counts and filtering of the bucket options are optional.

## Request behavior

The list parameters are:

| Parameter | Meaning |
| --- | --- |
| `page=N` | Requested page; invalid or zero values fall back to page 1 |
| `sort=column` | Sort by a declared sortable column |
| `dir=asc\|desc` | Sort direction; defaults to ascending |
| `filter.<key>=value` | Single-select filter; unknown values are ignored |
| `date=YYYY[-MM[-DD]]` | Date hierarchy selection; invalid values are ignored |
| `q=term` | Search term; ignored when no search columns are declared |
| `all=1` | Ignored |
| `per_page=...` | Ignored |

If the requested page is past the last page, the admin redirects to the last
page. For an empty result, page 1 is shown with an empty-state row.

`Request` remains available to module implementations for request-specific
scoping, such as tenant or permission checks.

## Preserving list state

List pages include a validated `next` parameter on add and edit links. The
current URL preserves page, sort, filters, date and search state. Add/edit
forms and delete confirmations keep that parameter, and successful operations
redirect back to it.

Only local URLs beneath the configured admin URL are accepted. External and
protocol-relative targets are ignored, and the module's normal list URL is used
instead. Percent-encoded path delimiters and dot segments are rejected at
multiple encoding depths, and `next` values are length-limited, so a redirect
cannot be normalized outside the admin prefix by the browser.

## Presentation

The list template renders:

- the requested rows;
- an empty-state row when there are no matches;
- “Showing X–Y of Z”;
- sortable column headers with `aria-sort` and a direction indicator when sorting is enabled;
- a single-select filter sidebar with All / Yes / No radios and dynamic dropdowns when filters are declared;
- a date hierarchy above the list when configured;
- a search box with a filtered-result summary when search columns are declared;
- previous/next links and a bounded set of page numbers with ellipses;
- translations through the admin catalog.

Pagination links preserve ordering, filters, date and search. Changing sort,
filters, date or search resets to page 1. The following admin message IDs
provide the labels:

| Message ID | Purpose |
| --- | --- |
| `no-items` | Empty list |
| `showing-items` | Range summary |
| `pagination` | Pagination navigation label |
| `previous` | Previous-page link |
| `next` | Next-page link |
| `filters` | Filter sidebar heading |
| `all` | “All” filter option |
| `yes` / `no` | Boolean filter options |
| `apply-filters` | Filter form submit |
| `clear-filters` | Clear-filters action |
| `date-hierarchy` | Date hierarchy navigation label |
| `all-dates` | Clear date selection |
| `search` / `search-placeholder` | Search box |
| `result-count` | Number of matching results |
| `total-count` | Unfiltered total shown next to the result count |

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
`query.ordering` to their own ordering mechanism, apply `query.filters`,
`query.date` and `query.search` to both the count and row queries, and return
the matching total. Add a unique tie-breaker to the ordering (usually the
primary key) so rows cannot move between pages when sort values are equal.
