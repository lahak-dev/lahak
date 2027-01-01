//! Operation history shared by the admin site and storage integrations.

use async_trait::async_trait;
use lahak_core::admin::AdminActor;
use lahak_core::extractors::TemplateMeta;
use lahak_core::i18n_args;
use lahak_core::state::AppState;
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};
use time::OffsetDateTime;
use uuid::Uuid;

use super::list::PageLink;

/// Number of recent actions shown on the admin dashboard.
pub const RECENT_ACTION_LIMIT: usize = 10;

/// Number of history entries shown per page.
pub const HISTORY_PAGE_SIZE: usize = 100;

/// Maximum number of characters stored in `object_repr`.
pub const OBJECT_REPR_MAX_CHARS: usize = 200;

/// The kind of operation recorded in the admin log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminAction {
    /// The object was created.
    Addition = 1,
    /// The object was changed.
    Change = 2,
    /// The object was deleted.
    Deletion = 3,
}

impl AdminAction {
    /// Return the stored integer representation.
    pub const fn as_i16(self) -> i16 {
        self as i16
    }

    /// Convert a stored integer back into an action.
    pub const fn from_i16(value: i16) -> Option<Self> {
        match value {
            1 => Some(Self::Addition),
            2 => Some(Self::Change),
            3 => Some(Self::Deletion),
            _ => None,
        }
    }

    /// Return whether this is an addition.
    pub const fn is_addition(self) -> bool {
        matches!(self, Self::Addition)
    }

    /// Return whether this is a change.
    pub const fn is_change(self) -> bool {
        matches!(self, Self::Change)
    }

    /// Return whether this is a deletion.
    pub const fn is_deletion(self) -> bool {
        matches!(self, Self::Deletion)
    }

    /// Fluent message ID used to label the action.
    pub const fn message_id(self) -> &'static str {
        match self {
            Self::Addition => "action-added",
            Self::Change => "action-changed",
            Self::Deletion => "action-deleted",
        }
    }
}

/// One stored operation.
#[derive(Clone, Debug)]
pub struct AdminLogEntry {
    /// Time of the operation.
    pub action_time: OffsetDateTime,
    /// User who performed the operation, if known.
    pub user_id: Option<Uuid>,
    /// Username captured when the operation was recorded.
    pub username: Option<String>,
    /// Model identifier associated with the operation.
    pub model_name: String,
    /// Identifier of the affected object.
    pub object_id: Option<String>,
    /// Display representation of the affected object.
    pub object_repr: String,
    /// Kind of operation.
    pub action: AdminAction,
}

/// A new operation to append to the log.
pub struct NewAdminLogEntry<'a> {
    /// Administrator performing the operation.
    pub actor: AdminActor,
    /// Model identifier associated with the operation.
    pub model_name: &'a str,
    /// Identifier of the affected object.
    pub object_id: Option<&'a str>,
    /// Display representation of the affected object.
    pub object_repr: &'a str,
    /// Kind of operation.
    pub action: AdminAction,
}

/// A page of an object's history.
#[derive(Clone, Debug)]
pub struct AdminHistoryPage {
    /// History entries on this page.
    pub entries: Vec<AdminLogEntry>,
    /// Total number of entries for the object.
    pub total: usize,
    /// Current page, starting at 1.
    pub page: usize,
    /// Entries per page.
    pub per_page: usize,
}

/// Errors returned by admin history storage.
#[derive(Debug, thiserror::Error)]
pub enum AdminHistoryError {
    /// The storage backend failed.
    #[error("admin history storage error: {0}")]
    Internal(String),
}

impl AdminHistoryError {
    /// Wrap an internal storage error.
    pub fn internal(error: impl std::fmt::Display) -> Self {
        Self::Internal(error.to_string())
    }
}

/// Storage contract for the admin operation log.
///
/// `lahak-admin` renders history when a host provides an implementation. Hosts
/// that mount the admin site without one keep the standard CRUD flows but do not
/// record or display operation history.
#[async_trait]
pub trait AdminHistory: Send + Sync + 'static {
    /// Append one operation to the log.
    async fn record(
        &self,
        state: &AppState,
        entry: NewAdminLogEntry<'_>,
    ) -> Result<(), AdminHistoryError>;

    /// Return the most recent operations performed by one user.
    async fn recent_for_user(
        &self,
        state: &AppState,
        user_id: Uuid,
        limit: usize,
    ) -> Result<Vec<AdminLogEntry>, AdminHistoryError>;

    /// Return one page of history for an object.
    async fn object_history(
        &self,
        state: &AppState,
        model_name: &str,
        object_id: &str,
        page: usize,
        per_page: usize,
    ) -> Result<AdminHistoryPage, AdminHistoryError>;
}

/// Shorten an object representation to the storage limit without splitting a
/// multi-byte character.
pub fn truncate_object_repr(value: &str) -> String {
    value.chars().take(OBJECT_REPR_MAX_CHARS).collect()
}

/// Format a history timestamp for display in the request's language.
///
/// Values are formatted in the offset they carry, which is UTC for rows read
/// from the database.
pub fn format_action_time(value: OffsetDateTime, meta: &TemplateMeta) -> String {
    meta.l10n().datetime_precise(value)
}

/// Characters escaped in a URL path segment. Unreserved characters, including
/// hyphens in UUIDs, are left as-is.
const PATH_SEGMENT: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'/')
    .add(b':')
    .add(b';')
    .add(b'<')
    .add(b'=')
    .add(b'>')
    .add(b'?')
    .add(b'@')
    .add(b'[')
    .add(b'\\')
    .add(b']')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}');

/// Percent-encode an object ID for use as a single URL path segment.
pub fn encode_path_segment(value: &str) -> String {
    utf8_percent_encode(value, PATH_SEGMENT).to_string()
}

/// Prepared pagination for the object history page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryPaginationView {
    /// Current page, starting at 1.
    pub page: usize,
    /// Total number of pages.
    pub total_pages: usize,
    /// Total number of history entries.
    pub total: usize,
    /// Numbered page links and ellipses.
    pub page_links: Vec<PageLink>,
    /// Whether a previous page exists.
    pub has_previous: bool,
    /// Whether a next page exists.
    pub has_next: bool,
    /// URL for the previous page.
    pub previous_url: String,
    /// URL for the next page.
    pub next_url: String,
    /// Localized previous-page label.
    pub previous_label: String,
    /// Localized next-page label.
    pub next_label: String,
    /// Localized pagination label.
    pub pagination_label: String,
    /// Localized entry-count text.
    pub entry_count_text: String,
}

/// Build the pagination state for an object history page.
pub fn build_history_pagination(
    meta: &TemplateMeta,
    path: &str,
    total: usize,
    page: usize,
    per_page: usize,
) -> HistoryPaginationView {
    let per_page = per_page.max(1);
    let total_pages = total.div_ceil(per_page).max(1);
    let page = page.clamp(1, total_pages);
    let page_links = history_page_links(total_pages, page, path);

    HistoryPaginationView {
        page,
        total_pages,
        total,
        page_links,
        has_previous: page > 1,
        has_next: page < total_pages,
        previous_url: history_page_url(path, page.saturating_sub(1)),
        next_url: history_page_url(path, page.saturating_add(1)),
        previous_label: meta.fluent("previous"),
        next_label: meta.fluent("next"),
        pagination_label: meta.fluent("pagination"),
        entry_count_text: meta.fluent_with_args(
            "history-entry-count",
            i18n_args!(
                "count" => total as i64,
                "formatted" => meta.l10n().number(total)
            ),
        ),
    }
}

fn history_page_url(path: &str, page: usize) -> String {
    if page <= 1 {
        path.to_owned()
    } else {
        format!("{path}?page={page}")
    }
}

fn history_page_links(total_pages: usize, current: usize, path: &str) -> Vec<PageLink> {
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
                    url: history_page_url(path, number),
                    current: number == current,
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{encode_path_segment, history_page_links, truncate_object_repr, AdminAction};

    #[test]
    fn action_flags_round_trip() {
        for action in [
            AdminAction::Addition,
            AdminAction::Change,
            AdminAction::Deletion,
        ] {
            assert_eq!(AdminAction::from_i16(action.as_i16()), Some(action));
        }
        assert_eq!(AdminAction::from_i16(0), None);
        assert_eq!(AdminAction::from_i16(4), None);
    }

    #[test]
    fn object_repr_truncation_respects_character_boundaries() {
        let value = "é".repeat(250);
        let truncated = truncate_object_repr(&value);
        assert_eq!(truncated.chars().count(), 200);
        assert_eq!(truncated, "é".repeat(200));
    }

    #[test]
    fn object_ids_are_percent_encoded_as_one_segment() {
        assert_eq!(encode_path_segment("user/1"), "user%2F1");
        assert_eq!(encode_path_segment("a b"), "a%20b");
        assert_eq!(
            encode_path_segment("7f1e6a2c-0a4b-4f4e-9a2c-2a2b2c2d2e2f"),
            "7f1e6a2c-0a4b-4f4e-9a2c-2a2b2c2d2e2f"
        );
    }

    #[test]
    fn pagination_links_preserve_the_history_path() {
        let links = history_page_links(3, 2, "/admin/user/1/history");
        assert_eq!(links.len(), 3);
        assert_eq!(links[0].url, "/admin/user/1/history");
        assert!(links[1].current);
        assert_eq!(links[2].url, "/admin/user/1/history?page=3");
    }
}
