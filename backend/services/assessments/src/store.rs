//! Postgres-backed store of assessments. Every statement is scoped by
//! `owner_id`, so other users' rows are indistinguishable from missing ones.

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AssessmentError;

/// One stored number of an assessment.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Row {
    pub id: Uuid,
    pub number: i32,
    pub owner_id: Uuid,
    pub title: String,
    pub catalog_version: i64,
    pub params: Value,
    pub passport: Value,
    pub status: String,
}

/// What [`Store::update`] changes, and for whom.
#[derive(Debug, Clone, Copy)]
pub struct Update<'a> {
    pub owner: Uuid,
    pub id: Uuid,
    pub fields: &'a Fields,
    pub expected_version: Option<i64>,
}

/// Editable fields of an assessment.
#[derive(Debug, Clone)]
pub struct Fields {
    pub title: String,
    pub params: Value,
    pub passport: Value,
    pub status: String,
}

/// Most assessments (distinct ids) one user may own.
pub const MAX_PER_OWNER: i64 = 200;
/// Page size when the caller names none.
pub const DEFAULT_PAGE: i64 = 50;
/// Largest page.
pub const MAX_PAGE: i64 = 200;

const COLUMNS: &str = "id, number, owner_id, title, catalog_version, params, passport, status";

/// Assessment store.
#[derive(Debug, Clone)]
pub struct Store {
    pool: PgPool,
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
    pub async fn migrate(&self) -> Result<(), AssessmentError> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        Ok(())
    }

    /// Checks that the database is reachable.
    ///
    /// # Errors
    /// Returns an error if the database does not answer.
    pub async fn ping(&self) -> Result<(), AssessmentError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Inserts number 1 of a new assessment pinned to `catalog_version`.
    ///
    /// # Errors
    /// `QuotaExceeded` at [`MAX_PER_OWNER`] assessments; database failure.
    pub async fn create(
        &self,
        owner: Uuid,
        catalog_version: i64,
        f: &Fields,
    ) -> Result<Row, AssessmentError> {
        let row = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "INSERT INTO assessments (id, number, owner_id, title, catalog_version, params, \
            passport, status) \
             SELECT $1, 1, $2, $3, $4, $5, $6, $7 \
             WHERE (SELECT count(DISTINCT id) FROM assessments WHERE owner_id = $2) < $8 \
             RETURNING {COLUMNS}"
        )))
        .bind(Uuid::new_v4())
        .bind(owner)
        .bind(&f.title)
        .bind(catalog_version)
        .bind(&f.params)
        .bind(&f.passport)
        .bind(&f.status)
        .bind(MAX_PER_OWNER)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(AssessmentError::QuotaExceeded(MAX_PER_OWNER))?;
        Ok(row)
    }

    /// Latest number of the caller's assessment.
    ///
    /// # Errors
    /// `NotFound` when absent or owned by someone else.
    pub async fn get_latest(&self, owner: Uuid, id: Uuid) -> Result<Row, AssessmentError> {
        sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM assessments WHERE id = $1 AND owner_id = $2 \
             ORDER BY number DESC LIMIT 1"
        )))
        .bind(id)
        .bind(owner)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(AssessmentError::NotFound)
    }

    /// One page of the latest number of each of the caller's assessments, newest first.
    ///
    /// # Errors
    /// Database failure.
    pub async fn list(
        &self,
        owner: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Row>, AssessmentError> {
        Ok(sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM ( \
                 SELECT DISTINCT ON (id) *, created_at AS ts FROM assessments \
                 WHERE owner_id = $1 ORDER BY id, number DESC \
             ) latest ORDER BY ts DESC, id LIMIT $2 OFFSET $3"
        )))
        .bind(owner)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Replaces editable fields of the latest number; catalog version and
    /// number stay untouched.
    ///
    /// With `expected_version`, the write happens only while the latest number
    /// is still pinned to it (the caller validated against that version).
    ///
    /// # Errors
    /// `NotFound` when absent or owned by someone else; `Conflict` when the
    /// latest number is pinned to another version than `expected_version`.
    pub async fn update(&self, u: &Update<'_>) -> Result<Row, AssessmentError> {
        let Update {
            owner,
            id,
            fields: f,
            expected_version,
        } = *u;
        let row = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "UPDATE assessments SET title = $3, params = $4, passport = $5, status = $6 \
             WHERE id = $1 AND owner_id = $2 \
               AND ($7::bigint IS NULL OR catalog_version = $7) \
               AND number = (SELECT max(number) FROM assessments WHERE id = $1 AND owner_id = $2) \
             RETURNING {COLUMNS}"
        )))
        .bind(id)
        .bind(owner)
        .bind(&f.title)
        .bind(&f.params)
        .bind(&f.passport)
        .bind(&f.status)
        .bind(expected_version)
        .fetch_optional(&self.pool)
        .await?;
        match row {
            Some(row) => Ok(row),
            // Distinguish "not yours / absent" from "pinned elsewhere now".
            None if expected_version.is_some() => {
                self.get_latest(owner, id).await?;
                Err(AssessmentError::Conflict)
            }
            None => Err(AssessmentError::NotFound),
        }
    }

    /// Inserts `number + 1` copying the latest number, pinned to
    /// `catalog_version`.
    ///
    /// # Errors
    /// `NotFound` when absent or owned by someone else; `Conflict` when a
    /// concurrent recalculation took the same number.
    pub async fn recalculate(
        &self,
        owner: Uuid,
        id: Uuid,
        catalog_version: i64,
    ) -> Result<Row, AssessmentError> {
        let result = sqlx::query_as::<_, Row>(sqlx::AssertSqlSafe(format!(
            "INSERT INTO assessments (id, number, owner_id, title, catalog_version, params, \
            passport, status) \
             SELECT id, number + 1, owner_id, title, $3, params, passport, status \
             FROM assessments WHERE id = $1 AND owner_id = $2 \
             ORDER BY number DESC LIMIT 1 \
             RETURNING {COLUMNS}"
        )))
        .bind(id)
        .bind(owner)
        .bind(catalog_version)
        .fetch_optional(&self.pool)
        .await;
        match result {
            Ok(Some(row)) => Ok(row),
            Ok(None) => Err(AssessmentError::NotFound),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                Err(AssessmentError::Conflict)
            }
            Err(e) => Err(e.into()),
        }
    }
}
