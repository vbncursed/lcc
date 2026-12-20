//! Statistics and cleanup queries over the journal.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::{error::DownloadError, store::Store};

/// Days in [`Summary::per_day`].
const SUMMARY_DAYS: i64 = 30;
/// Entries in [`Summary::top_users`].
const TOP_USERS: i64 = 10;

/// Downloads of one user; `user_email` is the latest snapshot (empty without downloads).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct UserCount {
    pub user_id: Uuid,
    pub user_email: String,
    pub count: i64,
}

/// Whole-journal figures for the admin dashboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub total_downloads: i64,
    pub active_users: i64,
    pub stored_bytes: i64,
    /// [`SUMMARY_DAYS`] entries, oldest first, the last one is today (UTC).
    pub per_day: Vec<(NaiveDate, i64)>,
    pub top_users: Vec<UserCount>,
}

/// Counts per user, with the latest email, for the users matching `$1`.
macro_rules! user_counts_sql {
    ($($tail:tt)*) => {
        concat!(
            "SELECT user_id, (array_agg(user_email ORDER BY created_at DESC))[1] AS user_email, \
             count(*) AS count FROM downloads ",
            $($tail)*
        )
    };
}

impl Store {
    /// Totals, the last [`SUMMARY_DAYS`] days and the [`TOP_USERS`] busiest users.
    ///
    /// # Errors
    /// [`DownloadError::Db`] on failure.
    pub async fn summary(&self) -> Result<Summary, DownloadError> {
        let (total_downloads, active_users) =
            sqlx::query_as("SELECT count(*), count(DISTINCT user_id) FROM downloads")
                .fetch_one(&self.pool)
                .await?;
        let stored_bytes = sqlx::query_scalar(
            "SELECT COALESCE(sum(d.size_bytes), 0)::bigint FROM downloads d \
             JOIN download_files f ON f.download_id = d.id WHERE d.file_expires_at > now()",
        )
        .fetch_one(&self.pool)
        .await?;
        let per_day = sqlx::query_as(
            "SELECT day, count(d.id) FROM ( \
                SELECT ((now() AT TIME ZONE 'UTC')::date - $1::int + i)::date AS day \
                FROM generate_series(1, $1::int) AS i) days \
             LEFT JOIN downloads d ON d.created_at >= day::timestamp AT TIME ZONE 'UTC' \
                AND d.created_at < (day + 1)::timestamp AT TIME ZONE 'UTC' \
             GROUP BY day ORDER BY day",
        )
        .bind(SUMMARY_DAYS)
        .fetch_all(&self.pool)
        .await?;
        let top_users = sqlx::query_as(concat!(
            "SELECT * FROM (",
            user_counts_sql!("GROUP BY user_id"),
            ") t ORDER BY count DESC, user_email LIMIT $1"
        ))
        .bind(TOP_USERS)
        .fetch_all(&self.pool)
        .await?;
        Ok(Summary {
            total_downloads,
            active_users,
            stored_bytes,
            per_day,
            top_users,
        })
    }

    /// Download counts of `user_ids`; users without downloads are absent.
    ///
    /// # Errors
    /// [`DownloadError::Db`] on failure.
    pub async fn count_by_users(&self, user_ids: &[Uuid]) -> Result<Vec<UserCount>, DownloadError> {
        Ok(
            sqlx::query_as(user_counts_sql!("WHERE user_id = ANY($1) GROUP BY user_id"))
                .bind(user_ids)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// Deletes the files past their expiry; the journal rows stay.
    ///
    /// # Errors
    /// [`DownloadError::Db`] on failure.
    // `< now()` here but `file` refuses at `<= now()`: an exact-expiry blob lingers until next purge.
    pub async fn purge_expired(&self) -> Result<u64, DownloadError> {
        let done = sqlx::query(
            "DELETE FROM download_files f USING downloads d \
             WHERE d.id = f.download_id AND d.file_expires_at < now()",
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected())
    }
}
