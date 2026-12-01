//! Postgres-backed admin operation history.

use async_trait::async_trait;
use lahak_admin::admin::history::{
    truncate_object_repr, AdminAction, AdminHistory, AdminHistoryError, AdminHistoryPage,
    AdminLogEntry, NewAdminLogEntry,
};
use lahak_core::state::AppState;
use time::OffsetDateTime;
use uuid::Uuid;

/// Admin history stored in the `lahak_admin_log` table.
#[derive(Clone, Copy, Debug, Default)]
pub struct DbAdminHistory;

#[derive(sqlx::FromRow)]
struct LogRow {
    action_time: OffsetDateTime,
    user_id: Option<Uuid>,
    username: Option<String>,
    model_name: String,
    object_id: Option<String>,
    object_repr: String,
    action_flag: i16,
}

impl LogRow {
    fn into_entry(self) -> Result<AdminLogEntry, AdminHistoryError> {
        let action = AdminAction::from_i16(self.action_flag).ok_or_else(|| {
            AdminHistoryError::internal(format!("invalid admin action flag: {}", self.action_flag))
        })?;
        Ok(AdminLogEntry {
            action_time: self.action_time,
            user_id: self.user_id,
            username: self.username,
            model_name: self.model_name,
            object_id: self.object_id,
            object_repr: self.object_repr,
            action,
        })
    }
}

#[async_trait]
impl AdminHistory for DbAdminHistory {
    async fn record(
        &self,
        state: &AppState,
        entry: NewAdminLogEntry<'_>,
    ) -> Result<(), AdminHistoryError> {
        let object_repr = truncate_object_repr(entry.object_repr);
        sqlx::query(
            "INSERT INTO lahak_admin_log
                (user_id, model_name, object_id, object_repr, action_flag, change_message)
             VALUES ($1, $2, $3, $4, $5, '')",
        )
        .bind(entry.actor.user_id)
        .bind(entry.model_name)
        .bind(entry.object_id)
        .bind(object_repr)
        .bind(entry.action.as_i16())
        .execute(&state.db_pool)
        .await
        .map_err(AdminHistoryError::internal)?;
        Ok(())
    }

    async fn recent_for_user(
        &self,
        state: &AppState,
        user_id: Uuid,
        limit: usize,
    ) -> Result<Vec<AdminLogEntry>, AdminHistoryError> {
        let limit = limit.clamp(1, 100) as i64;
        let rows = sqlx::query_as::<_, LogRow>(
            "SELECT l.action_time, l.user_id, u.username, l.model_name, l.object_id,
                    l.object_repr, l.action_flag
             FROM lahak_admin_log l
             LEFT JOIN lahak_users u ON u.id = l.user_id
             WHERE l.user_id = $1
             ORDER BY l.action_time DESC, l.id DESC
             LIMIT $2",
        )
        .bind(user_id)
        .bind(limit)
        .fetch_all(&state.db_pool)
        .await
        .map_err(AdminHistoryError::internal)?;

        rows.into_iter()
            .map(LogRow::into_entry)
            .collect::<Result<Vec<_>, _>>()
    }

    async fn object_history(
        &self,
        state: &AppState,
        model_name: &str,
        object_id: &str,
        page: usize,
        per_page: usize,
    ) -> Result<AdminHistoryPage, AdminHistoryError> {
        let per_page = per_page.max(1);
        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM lahak_admin_log WHERE model_name = $1 AND object_id = $2",
        )
        .bind(model_name)
        .bind(object_id)
        .fetch_one(&state.db_pool)
        .await
        .map_err(AdminHistoryError::internal)?;
        let total = usize::try_from(total).unwrap_or(usize::MAX);
        let total_pages = total.div_ceil(per_page).max(1);
        let page = page.clamp(1, total_pages);
        let offset = page.saturating_sub(1).saturating_mul(per_page);

        let rows = sqlx::query_as::<_, LogRow>(
            "SELECT l.action_time, l.user_id, u.username, l.model_name, l.object_id,
                    l.object_repr, l.action_flag
             FROM lahak_admin_log l
             LEFT JOIN lahak_users u ON u.id = l.user_id
             WHERE l.model_name = $1 AND l.object_id = $2
             ORDER BY l.action_time ASC, l.id ASC
             LIMIT $3 OFFSET $4",
        )
        .bind(model_name)
        .bind(object_id)
        .bind(per_page as i64)
        .bind(i64::try_from(offset).unwrap_or(i64::MAX))
        .fetch_all(&state.db_pool)
        .await
        .map_err(AdminHistoryError::internal)?;

        let entries = rows
            .into_iter()
            .map(LogRow::into_entry)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(AdminHistoryPage {
            entries,
            total,
            page,
            per_page,
        })
    }
}
