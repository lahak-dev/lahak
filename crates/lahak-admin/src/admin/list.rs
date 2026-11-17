//! Storage-neutral list state and pagination.
//!
//! The admin framework knows only how to describe a requested page and how to
//! render the resulting list controls. Modules translate [`ListQuery`] into
//! their own data-source calls and return a [`ListPage`].

use lahak_core::admin::AdminMeta;
use lahak_core::extractors::TemplateMeta;
use lahak_core::i18n_args;
use serde_json::Value;
use url::form_urlencoded;

/// Page size used by admin list pages unless a module overrides it.
pub const DEFAULT_PAGE_SIZE: usize = 100;

/// Hard upper bound for a module-configured page size.
pub const MAX_PAGE_SIZE: usize = 1_000;

/// Declarative list behavior for an admin module.
///
/// The page size is controlled by the server. There is intentionally no query
/// parameter to request a different size or to list every row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminListConfig {
    pub per_page: usize,
    pub sortable_columns: &'static [&'static str],
    pub default_ordering: &'static [&'static str],
}

impl AdminListConfig {
    pub const DEFAULT: Self = Self {
        per_page: DEFAULT_PAGE_SIZE,
        sortable_columns: &[],
        default_ordering: &[],
    };

    pub const fn new() -> Self {
        Self::DEFAULT
    }

    pub const fn per_page(mut self, per_page: usize) -> Self {
        self.per_page = per_page;
        self
    }

    pub const fn sortable(mut self, sortable_columns: &'static [&'static str]) -> Self {
        self.sortable_columns = sortable_columns;
        self
    }

    /// Set the ordering used when no explicit `sort` parameter is supplied.
    ///
    /// Prefix a column with `-` for descending order. Add a unique column such
    /// as the primary key as a tie-breaker so pagination is stable.
    pub const fn default_ordering(mut self, default_ordering: &'static [&'static str]) -> Self {
        self.default_ordering = default_ordering;
        self
    }

    /// Return the effective page size, constrained to a safe range.
    pub fn page_size(&self) -> usize {
        self.per_page.clamp(1, MAX_PAGE_SIZE)
    }
}

impl Default for AdminListConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A validated ordering directive for a module's own data source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListOrder {
    pub column: String,
    pub descending: bool,
}

/// A storage-neutral request for one page of admin list rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListQuery {
    pub page: usize,
    pub per_page: usize,
    pub ordering: Vec<ListOrder>,
}

impl ListQuery {
    pub fn new(page: usize, per_page: usize) -> Self {
        Self {
            page: page.max(1),
            per_page: per_page.clamp(1, MAX_PAGE_SIZE),
            ordering: Vec::new(),
        }
    }

    pub fn with_ordering(mut self, ordering: Vec<ListOrder>) -> Self {
        self.ordering = ordering;
        self
    }

    /// Zero-based offset for the requested page.
    ///
    /// Uses saturating arithmetic so hostile page values cannot overflow. A
    /// module should normally count matching rows first and clamp this offset
    /// to the total before querying.
    pub fn offset(&self) -> usize {
        self.page.saturating_sub(1).saturating_mul(self.per_page)
    }
}

/// Rows for one page plus the total number of matching rows.
pub struct ListPage {
    pub rows: Vec<Value>,
    pub total: usize,
}

impl ListPage {
    pub fn new(rows: Vec<Value>, total: usize) -> Self {
        Self { rows, total }
    }
}

/// Raw list parameters parsed from the query string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListParams {
    page: Option<usize>,
    sort: Option<ListOrder>,
}

impl ListParams {
    /// Parse the supported list parameters, ignoring unknown keys.
    ///
    /// `all` and `per_page` are deliberately ignored: page size is server
    /// controlled and an admin list can never request every row.
    pub fn parse(raw_query: Option<&str>) -> Self {
        let mut page = None;
        let mut sort_column = None;
        let mut descending = false;

        if let Some(raw_query) = raw_query {
            for (key, value) in form_urlencoded::parse(raw_query.as_bytes()) {
                match key.as_ref() {
                    "page" if !value.is_empty() => page = value.parse::<usize>().ok(),
                    "sort" if !value.is_empty() => sort_column = Some(value.into_owned()),
                    "dir" => descending = value.eq_ignore_ascii_case("desc"),
                    _ => {}
                }
            }
        }

        let sort = sort_column.map(|column| ListOrder { column, descending });
        Self { page, sort }
    }

    /// Resolve the raw parameters against a module's list configuration.
    pub fn resolve(&self, config: &AdminListConfig) -> ListQuery {
        let ordering = match &self.sort {
            Some(sort) if is_sortable(config, &sort.column) => vec![sort.clone()],
            _ => default_ordering(config.default_ordering),
        };
        ListQuery::new(self.page.unwrap_or(1), config.page_size()).with_ordering(ordering)
    }

    /// Return the explicitly requested sort, if any.
    pub fn requested_sort(&self) -> Option<&ListOrder> {
        self.sort.as_ref()
    }
}

fn is_sortable(config: &AdminListConfig, column: &str) -> bool {
    config.sortable_columns.contains(&column)
}

fn default_ordering(columns: &[&str]) -> Vec<ListOrder> {
    columns
        .iter()
        .filter_map(|column| {
            let column = column.trim();
            if column.is_empty() {
                return None;
            }

            let (column, descending) = match column.strip_prefix('-') {
                Some(column) if !column.is_empty() => (column, true),
                _ => (column, false),
            };
            Some(ListOrder {
                column: column.to_owned(),
                descending,
            })
        })
        .collect()
}

/// URL state used to build pagination and sort links.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ListUrlState {
    sort: Option<ListOrder>,
    page: Option<usize>,
}

impl ListUrlState {
    fn to_query(&self) -> String {
        let mut serializer = form_urlencoded::Serializer::new(String::new());
        if let Some(sort) = &self.sort {
            serializer.append_pair("sort", &sort.column);
            if sort.descending {
                serializer.append_pair("dir", "desc");
            }
        }
        if let Some(page) = self.page.filter(|page| *page > 1) {
            serializer.append_pair("page", &page.to_string());
        }

        let query = serializer.finish();
        if query.is_empty() {
            "?".to_owned()
        } else {
            format!("?{query}")
        }
    }
}

/// A prepared pagination link for the list template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLink {
    /// `None` represents an ellipsis between non-adjacent page numbers.
    pub number: Option<usize>,
    pub url: String,
    pub current: bool,
}

/// A prepared list column header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListColumnView {
    pub title: String,
    pub sort_url: Option<String>,
    pub aria_sort: Option<&'static str>,
}

/// Pagination and column state plus translated labels used by the list
/// template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListView {
    pub page: usize,
    pub per_page: usize,
    pub total: usize,
    pub total_pages: usize,
    pub showing_text: String,
    pub pagination_label: String,
    pub previous_label: String,
    pub next_label: String,
    pub has_previous: bool,
    pub has_next: bool,
    pub previous_url: String,
    pub next_url: String,
    pub page_links: Vec<PageLink>,
    pub show_pagination: bool,
    pub columns: Vec<ListColumnView>,
}

impl ListView {
    pub fn new(
        meta: &TemplateMeta,
        admin_meta: &'static AdminMeta,
        config: &AdminListConfig,
        params: &ListParams,
        query: &ListQuery,
        total: usize,
    ) -> Self {
        let per_page = query.per_page.max(1);
        let total_pages = total.div_ceil(per_page).max(1);
        let page = query.page.clamp(1, total_pages);
        let first = if total == 0 {
            0
        } else {
            page.saturating_sub(1)
                .saturating_mul(per_page)
                .saturating_add(1)
        };
        let last = page.saturating_mul(per_page).min(total);
        let showing_text = meta.fluent_with_args(
            "showing-items",
            i18n_args!(
                "first" => first as i64,
                "last" => last as i64,
                "total" => total as i64
            ),
        );

        let explicit_sort = params
            .requested_sort()
            .filter(|sort| is_sortable(config, &sort.column))
            .cloned();
        let page_links = page_links(total_pages, page, explicit_sort.as_ref());
        let has_previous = page > 1;
        let has_next = page < total_pages;

        let active_order = query.ordering.first();
        let columns = admin_meta
            .list_columns
            .iter()
            .map(|column| {
                let sortable = is_sortable(config, column);
                let active = active_order.is_some_and(|order| order.column.as_str() == *column);
                let descending = active && active_order.is_some_and(|order| order.descending);
                let sort_url = sortable.then(|| {
                    let next_descending = active && !descending;
                    ListUrlState {
                        sort: Some(ListOrder {
                            column: (*column).to_owned(),
                            descending: next_descending,
                        }),
                        page: None,
                    }
                    .to_query()
                });
                let aria_sort = if active {
                    Some(if descending {
                        "descending"
                    } else {
                        "ascending"
                    })
                } else if sortable {
                    Some("none")
                } else {
                    None
                };

                ListColumnView {
                    title: meta.fluent(&admin_meta.column_text_id(column)),
                    sort_url,
                    aria_sort,
                }
            })
            .collect();

        Self {
            page,
            per_page,
            total,
            total_pages,
            showing_text,
            pagination_label: meta.fluent("pagination"),
            previous_label: meta.fluent("previous"),
            next_label: meta.fluent("next"),
            has_previous,
            has_next,
            previous_url: page_url(page.saturating_sub(1), explicit_sort.as_ref()),
            next_url: page_url(page.saturating_add(1), explicit_sort.as_ref()),
            page_links,
            show_pagination: total_pages > 1,
            columns,
        }
    }
}

fn page_url(page: usize, sort: Option<&ListOrder>) -> String {
    ListUrlState {
        sort: sort.cloned(),
        page: Some(page),
    }
    .to_query()
}

fn page_links(total_pages: usize, current: usize, sort: Option<&ListOrder>) -> Vec<PageLink> {
    if total_pages <= 1 {
        return Vec::new();
    }

    let mut numbers = Vec::new();
    if total_pages <= 7 {
        numbers.extend(1..=total_pages);
    } else {
        numbers.push(1);
        let start = current.saturating_sub(2).max(2);
        let end = current.saturating_add(2).min(total_pages - 1);
        if start > 2 {
            numbers.push(0);
        }
        for number in start..=end {
            numbers.push(number);
        }
        if end < total_pages - 1 {
            numbers.push(0);
        }
        numbers.push(total_pages);
    }

    numbers
        .into_iter()
        .map(|number| {
            if number == 0 {
                PageLink {
                    number: None,
                    url: String::new(),
                    current: false,
                }
            } else {
                PageLink {
                    number: Some(number),
                    url: page_url(number, sort),
                    current: number == current,
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_page_size_is_used() {
        assert_eq!(AdminListConfig::new().page_size(), DEFAULT_PAGE_SIZE);
        assert_eq!(AdminListConfig::default().page_size(), DEFAULT_PAGE_SIZE);
    }

    #[test]
    fn page_size_is_clamped_to_a_safe_range() {
        assert_eq!(AdminListConfig::new().per_page(20).page_size(), 20);
        assert_eq!(AdminListConfig::new().per_page(0).page_size(), 1);
        assert_eq!(
            AdminListConfig::new().per_page(usize::MAX).page_size(),
            MAX_PAGE_SIZE
        );
    }

    #[test]
    fn page_parameters_are_parsed_and_invalid_values_default_to_one() {
        let config = AdminListConfig::default();
        assert_eq!(ListParams::parse(None).resolve(&config).page, 1);
        assert_eq!(ListParams::parse(Some("page=3")).resolve(&config).page, 3);
        assert_eq!(ListParams::parse(Some("page=0")).resolve(&config).page, 1);
        assert_eq!(
            ListParams::parse(Some("page=not-a-number"))
                .resolve(&config)
                .page,
            1
        );
    }

    #[test]
    fn listing_every_row_or_changing_page_size_is_not_supported() {
        let config = AdminListConfig::new().per_page(25);
        let query = ListParams::parse(Some("all=1&per_page=1000&page=2")).resolve(&config);
        assert_eq!(query.page, 2);
        assert_eq!(query.per_page, 25);
    }

    #[test]
    fn explicit_sorting_is_validated_against_sortable_columns() {
        let config = AdminListConfig::new()
            .sortable(&["username", "email"])
            .default_ordering(&["username"]);

        let query = ListParams::parse(Some("sort=email&dir=desc")).resolve(&config);
        assert_eq!(
            query.ordering,
            [ListOrder {
                column: "email".to_owned(),
                descending: true
            }]
        );

        let query = ListParams::parse(Some("sort=password&dir=desc")).resolve(&config);
        assert_eq!(
            query.ordering,
            [ListOrder {
                column: "username".to_owned(),
                descending: false
            }]
        );
    }

    #[test]
    fn an_invalid_direction_falls_back_to_ascending() {
        let config = AdminListConfig::new().sortable(&["username"]);
        let query = ListParams::parse(Some("sort=username&dir=sideways")).resolve(&config);
        assert!(!query.ordering[0].descending);
    }

    #[test]
    fn default_ordering_supports_descending_and_multiple_columns() {
        let config = AdminListConfig::new().default_ordering(&["-created_at", "id"]);
        let query = ListParams::parse(None).resolve(&config);
        assert_eq!(
            query.ordering,
            [
                ListOrder {
                    column: "created_at".to_owned(),
                    descending: true
                },
                ListOrder {
                    column: "id".to_owned(),
                    descending: false
                }
            ]
        );
    }

    #[test]
    fn sort_links_and_page_links_keep_the_url_state() {
        let descending = ListOrder {
            column: "username".to_owned(),
            descending: true,
        };
        assert_eq!(
            page_url(2, Some(&descending)),
            "?sort=username&dir=desc&page=2"
        );
        assert_eq!(page_url(1, Some(&descending)), "?sort=username&dir=desc");
        assert_eq!(page_url(1, None), "?");
    }

    #[test]
    fn offset_uses_saturating_arithmetic() {
        assert_eq!(ListQuery::new(1, 100).offset(), 0);
        assert_eq!(ListQuery::new(3, 100).offset(), 200);
        assert_eq!(ListQuery::new(usize::MAX, 100).offset(), usize::MAX);
    }

    #[test]
    fn small_page_counts_render_every_page() {
        let links = page_links(5, 3, None);
        let numbers: Vec<_> = links.into_iter().map(|link| link.number).collect();
        assert_eq!(numbers, [Some(1), Some(2), Some(3), Some(4), Some(5)]);
    }

    #[test]
    fn large_page_counts_add_ellipses() {
        let links = page_links(20, 10, None);
        let numbers: Vec<_> = links.into_iter().map(|link| link.number).collect();
        assert_eq!(
            numbers,
            [
                Some(1),
                None,
                Some(8),
                Some(9),
                Some(10),
                Some(11),
                Some(12),
                None,
                Some(20)
            ]
        );
    }

    #[test]
    fn page_links_cover_the_boundaries() {
        let first: Vec<_> = page_links(20, 1, None)
            .into_iter()
            .map(|link| link.number)
            .collect();
        assert_eq!(first, [Some(1), Some(2), Some(3), None, Some(20)]);

        let last: Vec<_> = page_links(20, 20, None)
            .into_iter()
            .map(|link| link.number)
            .collect();
        assert_eq!(last, [Some(1), None, Some(18), Some(19), Some(20)]);
    }
}
