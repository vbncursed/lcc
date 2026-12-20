//! Postgres-backed journal. File blobs sit in their own table and are read
//! only by [`Store::file`].

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::DownloadError;

/// One journal row (without the file).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Row {
    pub id: Uuid,
    pub user_id: Uuid,
    pub user_email: String,
    pub created_at: DateTime<Utc>,
    pub catalog_version: i64,
    pub params: Value,
    pub file_name: String,
    pub size_bytes: i64,
    pub file_expires_at: DateTime<Utc>,
    pub file_available: bool,
}

/// What [`Store::record`] saves.
#[derive(Debug, Clone, Copy)]
pub struct NewDownload<'a> {
    pub user_id: Uuid,
    pub user_email: &'a str,
    pub catalog_version: i64,
    pub params: &'a Value,
    pub file_name: &'a str,
    pub file: &'a [u8],
}

/// Journal filter: all users when `user_id` is `None`; `like` is a ready LIKE
/// pattern over the email snapshot (see [`common::sql::like_contains`]).
#[derive(Debug, Clone, Copy)]
pub struct Filter<'a> {
    pub user_id: Option<Uuid>,
    pub like: &'a str,
}

/// Row query ending in `$tail`; a macro because sqlx only takes literal SQL.
macro_rules! select_sql {
    ($($tail:tt)*) => {
        concat!(
            "SELECT d.id, d.user_id, d.user_email, d.created_at, d.catalog_version, \
             d.params, d.file_name, d.size_bytes, d.file_expires_at, \
             (d.file_expires_at > now() AND EXISTS \
                (SELECT 1 FROM download_files f WHERE f.download_id = d.id)) AS file_available \
             FROM downloads d ",
            $($tail)*
        )
    };
}

/// Journal filter shared by the page and the count.
macro_rules! filter_sql {
    () => {
        "WHERE ($1::uuid IS NULL OR d.user_id = $1) AND d.user_email ILIKE $2 ESCAPE '\\'"
    };
}

/// Journal store.
#[derive(Debug, Clone)]
pub struct Store {
    pub(crate) pool: PgPool,
}

impl Store {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Applies pending migrations.
    ///
    /// # Errors
    /// Returns an error if a migration fails.
    pub async fn migrate(&self) -> Result<(), DownloadError> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        Ok(())
    }

    /// Checks that the database is reachable.
    ///
    /// # Errors
    /// Returns an error if the database does not answer.
    pub async fn ping(&self) -> Result<(), DownloadError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Saves the row and its file in one transaction; the file expires
    /// `retention_days` from now.
    ///
    /// # Errors
    /// [`DownloadError::Db`] on failure.
    pub async fn record(
        &self,
        new: NewDownload<'_>,
        retention_days: i64,
    ) -> Result<Row, DownloadError> {
        let id = Uuid::new_v4();
        let size = i64::try_from(new.file.len()).unwrap_or(i64::MAX);
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO downloads (id, user_id, user_email, catalog_version, params, \
             file_name, size_bytes, file_expires_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, now() + make_interval(days => $8::int))",
        )
        .bind(id)
        .bind(new.user_id)
        .bind(new.user_email)
        .bind(new.catalog_version)
        .bind(new.params)
        .bind(new.file_name)
        .bind(size)
        .bind(retention_days)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO download_files (download_id, data) VALUES ($1, $2)")
            .bind(id)
            .bind(new.file)
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query_as(select_sql!("WHERE d.id = $1"))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(row)
    }

    /// One page of rows, newest first, plus the number of rows matching `filter`.
    /// `(limit, offset)` is the page window.
    ///
    /// # Errors
    /// [`DownloadError::Db`] on failure.
    pub async fn list(
        &self,
        filter: Filter<'_>,
        (limit, offset): (i64, i64),
    ) -> Result<(Vec<Row>, i64), DownloadError> {
        let rows = sqlx::query_as(select_sql!(
            filter_sql!(),
            " ORDER BY d.created_at DESC, d.id LIMIT $3 OFFSET $4"
        ))
        .bind(filter.user_id)
        .bind(filter.like)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        let total = sqlx::query_scalar(concat!("SELECT count(*) FROM downloads d ", filter_sql!()))
            .bind(filter.user_id)
            .bind(filter.like)
            .fetch_one(&self.pool)
            .await?;
        Ok((rows, total))
    }

    /// The file name and bytes of a download.
    ///
    /// # Errors
    /// [`DownloadError::NotFound`] without a record, [`DownloadError::FileGone`] when the
    /// file is past its expiry or was removed.
    pub async fn file(&self, id: Uuid) -> Result<(String, Vec<u8>), DownloadError> {
        let meta: Option<(String, bool)> = sqlx::query_as(
            "SELECT file_name, file_expires_at > now() FROM downloads WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        let (name, fresh) = meta.ok_or(DownloadError::NotFound)?;
        // expires <= now is gone; purge removes only expires < now, so the blob may outlive it briefly.
        if !fresh {
            return Err(DownloadError::FileGone);
        }
        let data: Option<Vec<u8>> =
            sqlx::query_scalar("SELECT data FROM download_files WHERE download_id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        data.map(|d| (name, d)).ok_or(DownloadError::FileGone)
    }
}
