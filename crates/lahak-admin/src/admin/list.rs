//! List state, pagination, and date filtering helpers.
//!
//! The admin framework describes a requested page and renders the resulting
//! list controls. Modules translate [`ListQuery`] into their own data-source
//! calls and return a [`ListPage`]. For PostgreSQL modules using
//! `sqlx::QueryBuilder`, [`apply_date_filter`] applies date hierarchy selections
//! directly.

use std::collections::BTreeMap;

use lahak_core::admin::AdminMeta;
use lahak_core::extractors::TemplateMeta;
use lahak_core::i18n_args;
use serde_json::Value;
use url::form_urlencoded;

use crate::admin::errors::AdminError;

/// Page size used by admin list pages unless a module overrides it.
pub const DEFAULT_PAGE_SIZE: usize = 100;

/// Hard upper bound for a module-configured page size.
pub const MAX_PAGE_SIZE: usize = 1_000;

/// Maximum number of characters accepted from the search box.
pub const MAX_SEARCH_LENGTH: usize = 200;

/// Declarative list behavior for an admin module.
///
/// The page size is controlled by the server. There is intentionally no query
/// parameter to request a different size or to list every row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminListConfig {
    /// Requested rows per page, clamped by [`AdminListConfig::page_size`].
    pub per_page: usize,
    /// Columns the user may sort by.
    pub sortable_columns: &'static [&'static str],
    /// Ordering applied when no explicit sort is requested.
    pub default_ordering: &'static [&'static str],
    /// Single-select filters shown beside the list.
    pub filters: &'static [AdminListFilter],
    /// Optional date field used for the calendar drill-down.
    pub date_hierarchy: Option<&'static str>,
    /// Columns included in the search box.
    pub search_columns: &'static [&'static str],
}

impl AdminListConfig {
    /// Default list behavior with no sorting, filters, or search.
    pub const DEFAULT: Self = Self {
        per_page: DEFAULT_PAGE_SIZE,
        sortable_columns: &[],
        default_ordering: &[],
        filters: &[],
        date_hierarchy: None,
        search_columns: &[],
    };

    /// Create a configuration with the default page size and no options.
    pub const fn new() -> Self {
        Self::DEFAULT
    }

    /// Set the requested page size.
    pub const fn per_page(mut self, per_page: usize) -> Self {
        self.per_page = per_page;
        self
    }

    /// Declare the columns the user may sort by.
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

    /// Declare the single-select filters shown beside the list.
    pub const fn filters(mut self, filters: &'static [AdminListFilter]) -> Self {
        self.filters = filters;
        self
    }

    /// Show a calendar drill-down for a date field.
    pub const fn date_hierarchy(mut self, field: &'static str) -> Self {
        self.date_hierarchy = Some(field);
        self
    }

    /// Enable the search box for the declared searchable fields.
    pub const fn search(mut self, search_columns: &'static [&'static str]) -> Self {
        self.search_columns = search_columns;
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
    /// Column to order by.
    pub column: String,
    /// Whether the order is descending.
    pub descending: bool,
}

/// A calendar selection for the list's date hierarchy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DateSelection {
    /// Selected year.
    pub year: i32,
    /// Selected month, when drilling into a year.
    pub month: Option<u8>,
    /// Selected day, when drilling into a month.
    pub day: Option<u8>,
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

impl DateSelection {
    /// Select a whole year.
    pub const fn year(year: i32) -> Self {
        Self {
            year,
            month: None,
            day: None,
        }
    }

    /// Select one month of a year.
    pub const fn month(year: i32, month: u8) -> Self {
        Self {
            year,
            month: Some(month),
            day: None,
        }
    }

    /// Select one day of a month.
    pub const fn day(year: i32, month: u8, day: u8) -> Self {
        Self {
            year,
            month: Some(month),
            day: Some(day),
        }
    }

    /// Parse a `YYYY`, `YYYY-MM`, or `YYYY-MM-DD` query value.
    pub fn parse(value: &str) -> Option<Self> {
        let parts: Vec<_> = value.split('-').collect();
        let (year, month, day) = match parts.as_slice() {
            [year] => (year.parse().ok()?, None, None),
            [year, month] => (year.parse().ok()?, Some(month.parse().ok()?), None),
            [year, month, day] => (
                year.parse().ok()?,
                Some(month.parse().ok()?),
                Some(day.parse().ok()?),
            ),
            _ => return None,
        };

        if !(1..=9999).contains(&year) {
            return None;
        }
        if month.is_some_and(|month| !(1..=12).contains(&month)) {
            return None;
        }
        if let (Some(month), Some(day)) = (month, day) {
            if day == 0 || day > days_in_month(year, month) {
                return None;
            }
        }

        Some(Self { year, month, day })
    }

    /// Format the selection as the canonical `date` query value.
    pub fn as_query_value(&self) -> String {
        match (self.month, self.day) {
            (None, _) => format!("{:04}", self.year),
            (Some(month), None) => format!("{:04}-{month:02}", self.year),
            (Some(month), Some(day)) => format!("{:04}-{month:02}-{day:02}", self.year),
        }
    }

    /// Whether this selection is the selected bucket or one of its parents.
    pub fn is_prefix_of(&self, other: &Self) -> bool {
        self.year == other.year
            && self.month.is_none_or(|month| Some(month) == other.month)
            && self.day.is_none_or(|day| Some(day) == other.day)
    }

    /// Return the half-open `[start, end)` date range matching this selection.
    ///
    /// Year selections cover January 1 through the end of the year, month
    /// selections cover the whole month, and day selections cover one day.
    pub fn bounds(&self) -> Result<(time::Date, time::Date), AdminError> {
        let invalid = || AdminError::bad_request("invalid date hierarchy value");
        let month = time::Month::try_from(self.month.unwrap_or(1)).map_err(|_| invalid())?;
        let start = time::Date::from_calendar_date(self.year, month, self.day.unwrap_or(1))
            .map_err(|_| invalid())?;
        let end = if self.day.is_some() {
            start.next_day().ok_or_else(invalid)?
        } else if let Some(month) = self.month {
            let (year, month) = if month == 12 {
                (self.year.checked_add(1).ok_or_else(invalid)?, 1)
            } else {
                (self.year, month + 1)
            };
            let month = time::Month::try_from(month).map_err(|_| invalid())?;
            time::Date::from_calendar_date(year, month, 1).map_err(|_| invalid())?
        } else {
            let year = self.year.checked_add(1).ok_or_else(invalid)?;
            time::Date::from_calendar_date(year, time::Month::January, 1).map_err(|_| invalid())?
        };
        Ok((start, end))
    }
}

/// Apply a date hierarchy selection to a PostgreSQL query builder.
///
/// Adds a half-open `[start, end)` predicate for `column` when `date` is
/// present. `column` must be a trusted SQL identifier chosen by the module,
/// never request input. The predicate works with both `date` and timestamp
/// columns.
pub fn apply_date_filter(
    builder: &mut sqlx::QueryBuilder<sqlx::Postgres>,
    column: &'static str,
    date: Option<&DateSelection>,
) -> Result<(), AdminError> {
    let Some(date) = date else {
        return Ok(());
    };
    let (start, end) = date.bounds()?;
    builder
        .push(" AND ")
        .push(column)
        .push(" >= ")
        .push_bind(start)
        .push(" AND ")
        .push(column)
        .push(" < ")
        .push_bind(end);
    Ok(())
}

/// One year, month, or day bucket supplied by a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateBucket {
    /// Bucket that this entry represents.
    pub selection: DateSelection,
    /// Display label for the bucket.
    pub label: String,
    /// Optional number of matching rows.
    pub count: Option<usize>,
}

impl DateBucket {
    /// Create a bucket with no row count.
    pub fn new(selection: DateSelection, label: impl Into<String>) -> Self {
        Self {
            selection,
            label: label.into(),
            count: None,
        }
    }

    /// Attach the number of matching rows to the bucket.
    pub fn with_count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
}

/// Date bucket options for the currently selected hierarchy level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DateHierarchyOptions {
    /// Year buckets.
    pub years: Vec<DateBucket>,
    /// Month buckets for the selected year.
    pub months: Vec<DateBucket>,
    /// Day buckets for the selected month.
    pub days: Vec<DateBucket>,
}

impl DateHierarchyOptions {
    /// Return whether the hierarchy has no year buckets.
    pub fn is_empty(&self) -> bool {
        self.years.is_empty()
    }
}

/// A rendered date hierarchy bucket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateBucketView {
    /// Display label, including the row count when known.
    pub label: String,
    /// URL selecting this bucket.
    pub url: String,
    /// Whether the bucket is on the path to the current selection.
    pub current: bool,
}

/// One row of date hierarchy buckets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateLevelView {
    /// Buckets at this hierarchy level.
    pub buckets: Vec<DateBucketView>,
}

/// The rendered date hierarchy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateHierarchyView {
    /// Localized hierarchy label.
    pub label: String,
    /// URL that clears the date selection.
    pub clear_url: String,
    /// Whether a date bucket is selected.
    pub has_selection: bool,
    /// Hierarchy levels from year to day.
    pub levels: Vec<DateLevelView>,
}

/// A declarative single-select list filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminListFilter {
    /// Query-string key used by this filter.
    pub key: &'static str,
    /// Optional Fluent message ID used as the filter title.
    pub title: Option<&'static str>,
    /// Filter behavior and available options.
    pub kind: AdminListFilterKind,
}

/// The kind of options a list filter offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminListFilterKind {
    /// A true/false filter.
    Boolean,
    /// A fixed set of choices.
    Choices(&'static [AdminFilterChoice]),
    /// Options are supplied by the module via `get_list_filter_options`.
    Dynamic,
}

/// One statically declared filter choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdminFilterChoice {
    /// Value stored in the query string.
    pub value: &'static str,
    /// Display label.
    pub label: &'static str,
}

impl AdminFilterChoice {
    /// Create a filter choice.
    pub const fn new(value: &'static str, label: &'static str) -> Self {
        Self { value, label }
    }
}

impl AdminListFilter {
    /// Create a boolean filter.
    pub const fn boolean(key: &'static str) -> Self {
        Self {
            key,
            title: None,
            kind: AdminListFilterKind::Boolean,
        }
    }

    /// Create a filter with a fixed set of choices.
    pub const fn choices(key: &'static str, choices: &'static [AdminFilterChoice]) -> Self {
        Self {
            key,
            title: None,
            kind: AdminListFilterKind::Choices(choices),
        }
    }

    /// Create a filter whose options come from the module at request time.
    pub const fn dynamic(key: &'static str) -> Self {
        Self {
            key,
            title: None,
            kind: AdminListFilterKind::Dynamic,
        }
    }

    /// Set the Fluent message ID used as the filter title.
    pub const fn title(mut self, title: &'static str) -> Self {
        self.title = Some(title);
        self
    }
}

/// A display label supplied by a module for a dynamic filter option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterLabel {
    /// A display-ready label, such as a group or tag name.
    Text(String),
    /// A Fluent message ID translated by the admin framework.
    MessageId(&'static str),
}

/// A single option for a dynamic filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterOption {
    /// Value stored in the query string.
    pub value: String,
    /// Display label.
    pub label: FilterLabel,
    /// Optional number of matching rows.
    pub count: Option<usize>,
}

impl FilterOption {
    /// Create a filter option with a display-ready label.
    pub fn text(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: FilterLabel::Text(label.into()),
            count: None,
        }
    }

    /// Create a filter option whose label is a Fluent message ID.
    pub fn message(value: impl Into<String>, label: &'static str) -> Self {
        Self {
            value: value.into(),
            label: FilterLabel::MessageId(label),
            count: None,
        }
    }

    /// Attach the number of matching rows to the option.
    pub fn with_count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
}

/// A validated filter selection passed to the module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListFilterValue {
    /// Filter key.
    pub key: String,
    /// Selected filter value.
    pub value: String,
}

/// One rendered filter option.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterOptionView {
    /// Value submitted by the option.
    pub value: String,
    /// Localized display label.
    pub label: String,
    /// Whether the option is selected.
    pub selected: bool,
}

/// A rendered single-select filter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterView {
    /// Filter key.
    pub key: String,
    /// Localized filter title.
    pub title: String,
    /// Whether the filter should render as a dropdown.
    pub dropdown: bool,
    /// Selectable options.
    pub options: Vec<FilterOptionView>,
}

/// A storage-neutral request for one page of admin list rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListQuery {
    /// Requested page, starting at 1.
    pub page: usize,
    /// Rows per page.
    pub per_page: usize,
    /// Ordering directives.
    pub ordering: Vec<ListOrder>,
    /// Active filter selections.
    pub filters: Vec<ListFilterValue>,
    /// Active date-hierarchy selection.
    pub date: Option<DateSelection>,
    /// Search term, when search is enabled.
    pub search: Option<String>,
}

impl ListQuery {
    /// Create a query for one page, clamping unsafe values.
    pub fn new(page: usize, per_page: usize) -> Self {
        Self {
            page: page.max(1),
            per_page: per_page.clamp(1, MAX_PAGE_SIZE),
            ordering: Vec::new(),
            filters: Vec::new(),
            date: None,
            search: None,
        }
    }

    /// Set the ordering directives.
    pub fn with_ordering(mut self, ordering: Vec<ListOrder>) -> Self {
        self.ordering = ordering;
        self
    }

    /// Set the active filter selections.
    pub fn with_filters(mut self, filters: Vec<ListFilterValue>) -> Self {
        self.filters = filters;
        self
    }

    /// Set the active date-hierarchy selection.
    pub fn with_date(mut self, date: Option<DateSelection>) -> Self {
        self.date = date;
        self
    }

    /// Set the search term.
    pub fn with_search(mut self, search: Option<String>) -> Self {
        self.search = search;
        self
    }

    /// Return the validated value selected for a filter key.
    pub fn filter(&self, key: &str) -> Option<&str> {
        self.filters
            .iter()
            .find(|filter| filter.key == key)
            .map(|filter| filter.value.as_str())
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
    /// Rows for the requested page.
    pub rows: Vec<Value>,
    /// Number of rows matching the current list constraints.
    pub total: usize,
    /// Number of rows before any search, filter or date constraint was applied.
    ///
    /// Modules that know this can supply it so the list can show Django-style
    /// "N results (M total)" text while the list is filtered.
    pub full_total: Option<usize>,
}

impl ListPage {
    /// Create a page of rows with the total matching count.
    pub fn new(rows: Vec<Value>, total: usize) -> Self {
        Self {
            rows,
            total,
            full_total: None,
        }
    }

    /// Supply the unfiltered row count used for the result summary.
    pub fn with_full_total(mut self, full_total: usize) -> Self {
        self.full_total = Some(full_total);
        self
    }
}

/// Raw list parameters parsed from the query string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListParams {
    page: Option<usize>,
    sort: Option<ListOrder>,
    filters: BTreeMap<String, String>,
    date: Option<DateSelection>,
    search: Option<String>,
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
        let mut filters = BTreeMap::new();
        let mut date = None;
        let mut search = None;

        if let Some(raw_query) = raw_query {
            for (key, value) in form_urlencoded::parse(raw_query.as_bytes()) {
                let key = key.as_ref();
                if let Some(filter_key) = key.strip_prefix("filter.") {
                    if !filter_key.is_empty() && !value.is_empty() {
                        filters.insert(filter_key.to_owned(), value.into_owned());
                    }
                    continue;
                }

                match key {
                    "page" if !value.is_empty() => page = value.parse::<usize>().ok(),
                    "sort" if !value.is_empty() => sort_column = Some(value.into_owned()),
                    "dir" => descending = value.eq_ignore_ascii_case("desc"),
                    "date" if !value.is_empty() => {
                        date = DateSelection::parse(value.as_ref());
                    }
                    "q" => {
                        let value = value.trim();
                        search = (!value.is_empty())
                            .then(|| value.chars().take(MAX_SEARCH_LENGTH).collect::<String>());
                    }
                    _ => {}
                }
            }
        }

        let sort = sort_column.map(|column| ListOrder { column, descending });
        Self {
            page,
            sort,
            filters,
            date,
            search,
        }
    }

    /// Resolve the raw parameters against a module's list configuration.
    pub fn resolve(&self, config: &AdminListConfig) -> ListQuery {
        let ordering = match &self.sort {
            Some(sort) if is_sortable(config, &sort.column) => vec![sort.clone()],
            _ => default_ordering(config.default_ordering),
        };
        let date = config.date_hierarchy.and(self.date);
        let search = if config.search_columns.is_empty() {
            None
        } else {
            self.search.clone()
        };
        ListQuery::new(self.page.unwrap_or(1), config.page_size())
            .with_ordering(ordering)
            .with_date(date)
            .with_search(search)
    }

    /// Return the explicitly requested sort, if any.
    pub fn requested_sort(&self) -> Option<&ListOrder> {
        self.sort.as_ref()
    }

    /// Return the explicitly requested sort when it names a sortable column.
    pub fn validated_sort(&self, config: &AdminListConfig) -> Option<&ListOrder> {
        self.requested_sort()
            .filter(|sort| is_sortable(config, &sort.column))
    }

    /// Return the selected date hierarchy bucket, if any.
    pub fn date(&self) -> Option<DateSelection> {
        self.date
    }

    /// Return the raw selected value for a filter key.
    pub fn raw_filter(&self, key: &str) -> Option<&str> {
        self.filters.get(key).map(String::as_str)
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
    filters: Vec<ListFilterValue>,
    date: Option<DateSelection>,
    search: Option<String>,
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
        for filter in &self.filters {
            serializer.append_pair(&format!("filter.{}", filter.key), &filter.value);
        }
        if let Some(date) = &self.date {
            serializer.append_pair("date", &date.as_query_value());
        }
        if let Some(search) = &self.search {
            serializer.append_pair("q", search);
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
    /// URL for the page, empty for an ellipsis.
    pub url: String,
    /// Whether this is the current page.
    pub current: bool,
}

/// A prepared list column header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListColumnView {
    /// Localized column title.
    pub title: String,
    /// URL that toggles sorting for the column, when sortable.
    pub sort_url: Option<String>,
    /// Value for the header's `aria-sort` attribute.
    pub aria_sort: Option<&'static str>,
}

/// Pagination and column state plus translated labels used by the list
/// template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListView {
    /// Current page, clamped to the available pages.
    pub page: usize,
    /// Rows per page.
    pub per_page: usize,
    /// Number of rows matching the current constraints.
    pub total: usize,
    /// Total number of pages.
    pub total_pages: usize,
    /// Localized "showing N–M" text.
    pub showing_text: String,
    /// Localized pagination label.
    pub pagination_label: String,
    /// Canonical URL of the list page.
    pub list_url: String,
    /// Localized previous-page label.
    pub previous_label: String,
    /// Localized next-page label.
    pub next_label: String,
    /// Whether a previous page exists.
    pub has_previous: bool,
    /// Whether a next page exists.
    pub has_next: bool,
    /// URL for the previous page.
    pub previous_url: String,
    /// URL for the next page.
    pub next_url: String,
    /// Numbered page links and ellipses.
    pub page_links: Vec<PageLink>,
    /// Whether to render pagination controls.
    pub show_pagination: bool,
    /// Column headers.
    pub columns: Vec<ListColumnView>,
    /// Active filter controls.
    pub filters: Vec<FilterView>,
    /// Hidden inputs that preserve filters when submitting other forms.
    pub filter_hidden_inputs: Vec<(String, String)>,
    /// URL that clears all filters.
    pub clear_filters_url: String,
    /// Whether at least one filter is active.
    pub has_active_filters: bool,
    /// Optional date hierarchy.
    pub date_hierarchy: Option<DateHierarchyView>,
    /// Whether search is enabled for this list.
    pub search_enabled: bool,
    /// Current search term.
    pub search_value: String,
    /// Localized search label.
    pub search_label: String,
    /// Localized search placeholder.
    pub search_placeholder: String,
    /// Hidden inputs that preserve other list state in the search form.
    pub search_hidden_inputs: Vec<(String, String)>,
    /// Whether to show the filtered/total result count.
    pub show_result_count: bool,
    /// Localized filtered result count.
    pub result_count_text: String,
    /// Localized unfiltered result count.
    pub total_count_text: String,
    /// URL that clears all list constraints.
    pub clear_all_url: String,
    /// Query string for the post-login `next` parameter.
    pub next_query: String,
}

/// Inputs used to build a [`ListView`].
pub struct ListViewInput<'a> {
    /// Request template metadata.
    pub meta: &'a TemplateMeta,
    /// Admin metadata for the current module.
    pub admin_meta: &'static AdminMeta,
    /// Module list configuration.
    pub config: &'a AdminListConfig,
    /// Raw query parameters.
    pub params: &'a ListParams,
    /// Resolved list query.
    pub query: &'a ListQuery,
    /// Number of rows matching the current constraints.
    pub total: usize,
    /// Optional unfiltered row count.
    pub full_total: Option<usize>,
    /// Rendered filters.
    pub filters: Vec<FilterView>,
    /// Optional date hierarchy options.
    pub date_hierarchy: Option<DateHierarchyOptions>,
    /// Current list path.
    pub path: &'a str,
}

impl ListView {
    /// Build the template view for a list page.
    pub fn new(input: ListViewInput<'_>) -> Self {
        let ListViewInput {
            meta,
            admin_meta,
            config,
            params,
            query,
            total,
            full_total,
            filters,
            date_hierarchy,
            path,
        } = input;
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
        // Build the range as one bidi-isolated string. Fluent isolates each
        // interpolation separately, so passing the two numbers as separate
        // arguments would let an en dash reorder in RTL ("2–1"). A single
        // left-to-right isolate keeps "1–2" together.
        let l10n = meta.l10n();
        let range = format!(
            "\u{2066}{}\u{2013}{}\u{2069}",
            l10n.number(first),
            l10n.number(last)
        );
        let showing_text = meta.fluent_with_args(
            "showing-items",
            i18n_args!(
                "range" => range,
                "total" => l10n.number(total)
            ),
        );

        let explicit_sort = params.validated_sort(config).cloned();
        let active_filters = query.filters.clone();
        let date = query.date;
        let search = query.search.clone();
        let page_links = page_links(
            path,
            total_pages,
            page,
            explicit_sort.as_ref(),
            &active_filters,
            date,
            search.as_deref(),
        );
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
                    list_url(
                        path,
                        ListUrlState {
                            sort: Some(ListOrder {
                                column: (*column).to_owned(),
                                descending: next_descending,
                            }),
                            filters: active_filters.clone(),
                            date,
                            search: search.clone(),
                            page: None,
                        },
                    )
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

        let mut non_filter_inputs = Vec::new();
        if let Some(sort) = &explicit_sort {
            non_filter_inputs.push(("sort".to_owned(), sort.column.clone()));
            if sort.descending {
                non_filter_inputs.push(("dir".to_owned(), "desc".to_owned()));
            }
        }
        if let Some(date) = date {
            non_filter_inputs.push(("date".to_owned(), date.as_query_value()));
        }

        let mut search_hidden_inputs = non_filter_inputs.clone();
        for filter in &active_filters {
            search_hidden_inputs.push((format!("filter.{}", filter.key), filter.value.clone()));
        }

        let mut filter_hidden_inputs = non_filter_inputs;
        if let Some(search) = &search {
            filter_hidden_inputs.push(("q".to_owned(), search.clone()));
        }

        let clear_filters_url = list_url(
            path,
            ListUrlState {
                sort: explicit_sort.clone(),
                filters: Vec::new(),
                date,
                search: search.clone(),
                page: None,
            },
        );

        let current_url = list_url(
            path,
            ListUrlState {
                sort: explicit_sort.clone(),
                filters: active_filters.clone(),
                date,
                search: search.clone(),
                page: Some(page),
            },
        );
        let next_query = {
            let mut serializer = form_urlencoded::Serializer::new(String::new());
            serializer.append_pair("next", &current_url);
            format!("?{}", serializer.finish())
        };

        let date_hierarchy = date_hierarchy.and_then(|options| {
            if options.is_empty() {
                return None;
            }

            let make_level = |buckets: Vec<DateBucket>| DateLevelView {
                buckets: buckets
                    .into_iter()
                    .map(|bucket| {
                        let current =
                            date.is_some_and(|selected| bucket.selection.is_prefix_of(&selected));
                        let label = match bucket.count {
                            Some(count) => format!("{} ({count})", bucket.label),
                            None => bucket.label,
                        };
                        DateBucketView {
                            label,
                            url: list_url(
                                path,
                                ListUrlState {
                                    sort: explicit_sort.clone(),
                                    filters: active_filters.clone(),
                                    date: Some(bucket.selection),
                                    search: search.clone(),
                                    page: None,
                                },
                            ),
                            current,
                        }
                    })
                    .collect(),
            };

            let mut levels = vec![make_level(options.years)];
            if !options.months.is_empty() {
                levels.push(make_level(options.months));
            }
            if !options.days.is_empty() {
                levels.push(make_level(options.days));
            }

            Some(DateHierarchyView {
                label: meta.fluent("date-hierarchy"),
                clear_url: list_url(
                    path,
                    ListUrlState {
                        sort: explicit_sort.clone(),
                        filters: active_filters.clone(),
                        date: None,
                        search: search.clone(),
                        page: None,
                    },
                ),
                has_selection: date.is_some(),
                levels,
            })
        });

        let full_total = full_total.unwrap_or(total);
        let show_result_count = !config.search_columns.is_empty() && full_total != total;
        let (result_count_text, total_count_text) = if show_result_count {
            (
                meta.fluent_with_args(
                    "result-count",
                    i18n_args!(
                        "count" => total as i64,
                        "formatted" => meta.l10n().number(total)
                    ),
                ),
                meta.fluent_with_args(
                    "total-count",
                    i18n_args!("formatted" => meta.l10n().number(full_total)),
                ),
            )
        } else {
            (String::new(), String::new())
        };

        Self {
            page,
            per_page,
            total,
            total_pages,
            showing_text,
            pagination_label: meta.fluent("pagination"),
            list_url: path.to_owned(),
            previous_label: meta.fluent("previous"),
            next_label: meta.fluent("next"),
            has_previous,
            has_next,
            previous_url: page_url_for(
                path,
                page.saturating_sub(1),
                explicit_sort.as_ref(),
                &active_filters,
                date,
                search.as_deref(),
            ),
            next_url: page_url_for(
                path,
                page.saturating_add(1),
                explicit_sort.as_ref(),
                &active_filters,
                date,
                search.as_deref(),
            ),
            page_links,
            show_pagination: total_pages > 1,
            columns,
            filters,
            filter_hidden_inputs,
            clear_filters_url,
            has_active_filters: !active_filters.is_empty(),
            date_hierarchy,
            search_enabled: !config.search_columns.is_empty(),
            search_value: search.clone().unwrap_or_default(),
            search_label: meta.fluent("search"),
            search_placeholder: meta.fluent("search-placeholder"),
            search_hidden_inputs,
            show_result_count,
            result_count_text,
            total_count_text,
            clear_all_url: path.to_owned(),
            next_query,
        }
    }
}

fn list_url(path: &str, state: ListUrlState) -> String {
    let query = state.to_query();
    if query == "?" {
        path.to_owned()
    } else {
        format!("{path}{query}")
    }
}

fn page_url_for(
    path: &str,
    page: usize,
    sort: Option<&ListOrder>,
    filters: &[ListFilterValue],
    date: Option<DateSelection>,
    search: Option<&str>,
) -> String {
    list_url(
        path,
        ListUrlState {
            sort: sort.cloned(),
            filters: filters.to_vec(),
            date,
            search: search.map(str::to_owned),
            page: Some(page),
        },
    )
}

fn page_url(
    page: usize,
    sort: Option<&ListOrder>,
    filters: &[ListFilterValue],
    date: Option<DateSelection>,
    search: Option<&str>,
) -> String {
    ListUrlState {
        sort: sort.cloned(),
        filters: filters.to_vec(),
        date,
        search: search.map(str::to_owned),
        page: Some(page),
    }
    .to_query()
}

/// Build a list URL query string for a page, preserving sort, filters, date
/// and search.
pub fn list_page_url(
    page: usize,
    sort: Option<&ListOrder>,
    filters: &[ListFilterValue],
    date: Option<DateSelection>,
    search: Option<&str>,
) -> String {
    page_url(page, sort, filters, date, search)
}

fn page_links(
    path: &str,
    total_pages: usize,
    current: usize,
    sort: Option<&ListOrder>,
    filters: &[ListFilterValue],
    date: Option<DateSelection>,
    search: Option<&str>,
) -> Vec<PageLink> {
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
                    url: page_url_for(path, number, sort, filters, date, search),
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
            page_url(2, Some(&descending), &[], None, None),
            "?sort=username&dir=desc&page=2"
        );
        assert_eq!(
            page_url(1, Some(&descending), &[], None, None),
            "?sort=username&dir=desc"
        );
        assert_eq!(page_url(1, None, &[], None, None), "?");
    }

    #[test]
    fn rendered_list_urls_are_root_relative() {
        let descending = ListOrder {
            column: "username".to_owned(),
            descending: true,
        };
        assert_eq!(
            page_url_for("/admin/user/", 2, Some(&descending), &[], None, None),
            "/admin/user/?sort=username&dir=desc&page=2"
        );
        assert_eq!(
            page_url_for("/admin/user/", 1, None, &[], None, None),
            "/admin/user/"
        );
    }

    #[test]
    fn filter_parameters_are_parsed_once_per_key() {
        let params = ListParams::parse(Some(
            "filter.is_active=false&filter.group=abc&filter.is_active=true",
        ));
        assert_eq!(params.raw_filter("is_active"), Some("true"));
        assert_eq!(params.raw_filter("group"), Some("abc"));
        assert_eq!(params.raw_filter("unknown"), None);

        let params = ListParams::parse(Some("filter.is_active="));
        assert_eq!(params.raw_filter("is_active"), None);
    }

    #[test]
    fn filter_values_are_preserved_in_urls() {
        let filters = [
            ListFilterValue {
                key: "is_active".to_owned(),
                value: "false".to_owned(),
            },
            ListFilterValue {
                key: "group".to_owned(),
                value: "abc def".to_owned(),
            },
        ];
        let descending = ListOrder {
            column: "username".to_owned(),
            descending: true,
        };
        assert_eq!(
            page_url(2, Some(&descending), &filters, None, None),
            "?sort=username&dir=desc&filter.is_active=false&filter.group=abc+def&page=2"
        );
    }

    #[test]
    fn date_selections_parse_and_format_canonical_values() {
        assert_eq!(
            DateSelection::parse("2024"),
            Some(DateSelection::year(2024))
        );
        assert_eq!(
            DateSelection::parse("2024-02"),
            Some(DateSelection::month(2024, 2))
        );
        assert_eq!(
            DateSelection::parse("2024-02-20"),
            Some(DateSelection::day(2024, 2, 20))
        );
        assert_eq!(DateSelection::parse("2024-13"), None);
        assert_eq!(DateSelection::parse("2024-02-32"), None);
        assert_eq!(DateSelection::parse("2023-02-29"), None);
        assert_eq!(DateSelection::parse("2024-04-31"), None);
        assert_eq!(
            DateSelection::parse("2024-02-29"),
            Some(DateSelection::day(2024, 2, 29))
        );
        assert_eq!(DateSelection::parse("not-a-date"), None);
        assert_eq!(DateSelection::year(2024).as_query_value(), "2024");
        assert_eq!(DateSelection::month(2024, 2).as_query_value(), "2024-02");
        assert_eq!(
            DateSelection::day(2024, 2, 20).as_query_value(),
            "2024-02-20"
        );
    }

    #[test]
    fn date_buckets_mark_the_selected_path() {
        let year = DateSelection::year(2024);
        let month = DateSelection::month(2024, 2);
        assert!(year.is_prefix_of(&month));
        assert!(month.is_prefix_of(&DateSelection::day(2024, 2, 20)));
        assert!(!year.is_prefix_of(&DateSelection::year(2023)));
        assert!(!DateSelection::day(2024, 2, 19).is_prefix_of(&DateSelection::day(2024, 2, 20)));
    }

    #[test]
    fn date_selections_resolve_to_half_open_ranges() {
        let date = |year, month, day| {
            time::Date::from_calendar_date(year, time::Month::try_from(month).unwrap(), day)
                .unwrap()
        };
        assert_eq!(
            DateSelection::year(2024).bounds().unwrap(),
            (date(2024, 1, 1), date(2025, 1, 1))
        );
        assert_eq!(
            DateSelection::month(2024, 12).bounds().unwrap(),
            (date(2024, 12, 1), date(2025, 1, 1))
        );
        assert_eq!(
            DateSelection::month(2024, 2).bounds().unwrap(),
            (date(2024, 2, 1), date(2024, 3, 1))
        );
        assert_eq!(
            DateSelection::day(2024, 2, 29).bounds().unwrap(),
            (date(2024, 2, 29), date(2024, 3, 1))
        );
        assert!(DateSelection {
            year: 2024,
            month: Some(13),
            day: None,
        }
        .bounds()
        .is_err());
        assert!(DateSelection::day(2023, 2, 29).bounds().is_err());
    }

    #[test]
    fn date_filter_appends_half_open_range_predicate() {
        let mut builder =
            sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT * FROM items WHERE TRUE");
        apply_date_filter(
            &mut builder,
            "created_at",
            Some(&DateSelection::month(2024, 2)),
        )
        .unwrap();
        assert_eq!(
            builder.sql().as_ref(),
            "SELECT * FROM items WHERE TRUE AND created_at >= $1 AND created_at < $2"
        );

        let mut builder =
            sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT * FROM items WHERE TRUE");
        apply_date_filter(&mut builder, "created_at", None).unwrap();
        assert_eq!(builder.sql().as_ref(), "SELECT * FROM items WHERE TRUE");
    }

    #[test]
    fn date_values_are_preserved_in_urls() {
        let date = DateSelection::month(2024, 2);
        assert_eq!(
            page_url(2, None, &[], Some(date), None),
            "?date=2024-02&page=2"
        );
    }

    #[test]
    fn date_is_ignored_without_a_date_hierarchy() {
        let params = ListParams::parse(Some("date=2024"));
        assert_eq!(params.resolve(&AdminListConfig::default()).date, None);
        assert_eq!(
            params
                .resolve(&AdminListConfig::new().date_hierarchy("created_at"))
                .date,
            Some(DateSelection::year(2024))
        );
    }

    #[test]
    fn search_is_trimmed_capped_and_requires_search_columns() {
        let config = AdminListConfig::new().search(&["username"]);
        let query = ListParams::parse(Some("q=%20alice%20")).resolve(&config);
        assert_eq!(query.search.as_deref(), Some("alice"));

        let long = "x".repeat(MAX_SEARCH_LENGTH + 10);
        let query = ListParams::parse(Some(&format!("q={long}"))).resolve(&config);
        assert_eq!(
            query.search.as_deref().map(str::len),
            Some(MAX_SEARCH_LENGTH)
        );

        assert_eq!(
            ListParams::parse(Some("q=alice"))
                .resolve(&AdminListConfig::default())
                .search,
            None
        );
    }

    #[test]
    fn search_values_are_preserved_in_urls() {
        assert_eq!(
            page_url(2, None, &[], None, Some("alice smith")),
            "?q=alice+smith&page=2"
        );
    }

    #[test]
    fn list_features_are_opt_in() {
        let config = AdminListConfig::default();
        let query = ListParams::parse(Some(
            "sort=username&filter.is_active=true&date=2024&q=alice",
        ))
        .resolve(&config);
        assert!(query.ordering.is_empty());
        assert!(query.filters.is_empty());
        assert_eq!(query.date, None);
        assert_eq!(query.search, None);
        assert_eq!(query.per_page, DEFAULT_PAGE_SIZE);
    }

    #[test]
    fn offset_uses_saturating_arithmetic() {
        assert_eq!(ListQuery::new(1, 100).offset(), 0);
        assert_eq!(ListQuery::new(3, 100).offset(), 200);
        assert_eq!(ListQuery::new(usize::MAX, 100).offset(), usize::MAX);
    }

    #[test]
    fn small_page_counts_render_every_page() {
        let links = page_links("/admin/item/", 5, 3, None, &[], None, None);
        let numbers: Vec<_> = links.into_iter().map(|link| link.number).collect();
        assert_eq!(numbers, [Some(1), Some(2), Some(3), Some(4), Some(5)]);
    }

    #[test]
    fn large_page_counts_add_ellipses() {
        let links = page_links("/admin/item/", 20, 10, None, &[], None, None);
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
        let first: Vec<_> = page_links("/admin/item/", 20, 1, None, &[], None, None)
            .into_iter()
            .map(|link| link.number)
            .collect();
        assert_eq!(first, [Some(1), Some(2), Some(3), None, Some(20)]);

        let last: Vec<_> = page_links("/admin/item/", 20, 20, None, &[], None, None)
            .into_iter()
            .map(|link| link.number)
            .collect();
        assert_eq!(last, [Some(1), None, Some(18), Some(19), Some(20)]);
    }
}
