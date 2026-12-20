//! Postgres-backed store of immutable catalog versions.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgPool;

use crate::{error::CatalogError, legacy_format, legacy_hint};

type VersionRow = (i64, DateTime<Utc>, String, bool);

/// Catalog version metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionInfo {
    pub id: i64,
    pub created_at: DateTime<Utc>,
    pub source: String,
    pub active: bool,
}

impl From<VersionRow> for VersionInfo {
    fn from((id, created_at, source, active): VersionRow) -> Self {
        Self {
            id,
            created_at,
            source,
            active,
        }
    }
}

/// Full reference data of one version.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub version: i64,
    pub tables: BTreeMap<String, Vec<Value>>,
}

/// Form schema of one version.
#[derive(Debug, Clone, PartialEq)]
pub struct FormSchema {
    pub version: i64,
    pub schema: Value,
}

/// The PAT applicability matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct MatrixDoc {
    pub source: String,
    pub updated_at: DateTime<Utc>,
    pub data: Value,
}

/// Catalog store. `create_version` is the only write path.
#[derive(Debug, Clone)]
pub struct Store {
    pool: PgPool,
}

fn validate_version(
    form_schema: &Value,
    tables: &BTreeMap<String, Vec<Value>>,
) -> Result<(), CatalogError> {
    if !form_schema.is_object() {
        return Err(CatalogError::InvalidData("form schema must be an object"));
    }
    if tables.values().flatten().any(|row| !row.is_object()) {
        return Err(CatalogError::InvalidData("rows must be objects"));
    }
    Ok(())
}

async fn insert_rows(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    version_id: i64,
    table: String,
    rows: Vec<Value>,
) -> Result<(), CatalogError> {
    sqlx::query(
        "INSERT INTO catalog_rows (version_id, table_name, row_no, data) \
         SELECT $1, $2, (t.n - 1)::int, t.d \
         FROM unnest($3::jsonb[]) WITH ORDINALITY AS t(d, n)",
    )
    .bind(version_id)
    .bind(table)
    .bind(rows)
    .execute(&mut **tx)
    .await?;
    Ok(())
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
    pub async fn migrate(&self) -> Result<(), CatalogError> {
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        Ok(())
    }

    /// Checks that the database is reachable.
    ///
    /// # Errors
    /// Returns an error if the database does not answer.
    pub async fn ping(&self) -> Result<(), CatalogError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Creates a new immutable version, optionally making it the active one
    /// (atomically deactivating the previous active version).
    ///
    /// # Errors
    /// Returns an error if the form schema is not a JSON object or the
    /// database fails.
    // why: public store API with ~15 call sites, a params struct is churn for no gain
    #[allow(clippy::too_many_arguments)]
    pub async fn create_version(
        &self,
        source: &str,
        form_schema: Value,
        tables: BTreeMap<String, Vec<Value>>,
        activate: bool,
    ) -> Result<i64, CatalogError> {
        validate_version(&form_schema, &tables)?;
        let mut tx = self.pool.begin().await?;
        if activate {
            sqlx::query("UPDATE catalog_versions SET active = false WHERE active")
                .execute(&mut *tx)
                .await?;
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO catalog_versions (source, active, form_schema) \
             VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(source)
        .bind(activate)
        .bind(form_schema)
        .fetch_one(&mut *tx)
        .await?;
        for (name, rows) in tables {
            insert_rows(&mut tx, id, name, rows).await?;
        }
        tx.commit().await?;
        Ok(id)
    }

    /// All versions, newest first.
    ///
    /// # Errors
    /// Returns an error on database failure.
    pub async fn list_versions(&self) -> Result<Vec<VersionInfo>, CatalogError> {
        let rows: Vec<VersionRow> = sqlx::query_as(
            "SELECT id, created_at, source, active FROM catalog_versions ORDER BY id DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(VersionInfo::from).collect())
    }

    /// The active version.
    ///
    /// # Errors
    /// [`CatalogError::NoActiveVersion`] if none is active.
    pub async fn active_version(&self) -> Result<VersionInfo, CatalogError> {
        let row: Option<VersionRow> = sqlx::query_as(
            "SELECT id, created_at, source, active FROM catalog_versions WHERE active",
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(VersionInfo::from)
            .ok_or(CatalogError::NoActiveVersion)
    }

    /// Form schema of `version` (`None` = active).
    ///
    /// # Errors
    /// `VersionNotFound` for an unknown version, `NoActiveVersion` if `None`
    /// is requested and nothing is active.
    pub async fn form_schema(&self, version: Option<i64>) -> Result<FormSchema, CatalogError> {
        let id = self.resolve(version).await?;
        let mut schema = self.stored_schema(id).await?;
        let needs_hint = legacy_hint::needs_recovery(&schema);
        let needs_formats = legacy_format::needs_recovery(&schema);
        if needs_hint || needs_formats {
            let template = self.export_template(id).await?;
            if needs_formats {
                legacy_format::recover(&mut schema, template.as_ref());
            }
            if needs_hint {
                self.recover_hint(id, &mut schema, template.as_ref())
                    .await?;
            }
        }
        Ok(FormSchema {
            version: id,
            schema,
        })
    }

    async fn stored_schema(&self, id: i64) -> Result<Value, CatalogError> {
        let schema: Option<Value> =
            sqlx::query_scalar("SELECT form_schema FROM catalog_versions WHERE id = $1")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        schema.ok_or(CatalogError::VersionNotFound(id))
    }

    async fn export_template(
        &self,
        id: i64,
    ) -> Result<Option<export_model::ExportTemplate>, CatalogError> {
        let rows: Vec<(String, Value)> = sqlx::query_as(
            "SELECT table_name, data FROM catalog_rows WHERE version_id = $1 \
             AND table_name IN ('__export_template', '__export_cells') ORDER BY table_name, row_no",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let mut tables: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (name, row) in rows {
            tables.entry(name).or_default().push(row);
        }
        Ok(export_model::tables::from_rows(
            tables
                .get(export_model::tables::TEMPLATE_TABLE)
                .map_or(&[], Vec::as_slice),
            tables
                .get(export_model::tables::CELLS_TABLE)
                .map_or(&[], Vec::as_slice),
        )
        .ok())
    }

    async fn recover_hint(
        &self,
        id: i64,
        schema: &mut Value,
        template: Option<&export_model::ExportTemplate>,
    ) -> Result<(), CatalogError> {
        let row: Option<Value> = sqlx::query_scalar(
            "SELECT data FROM catalog_rows WHERE version_id = $1 AND table_name = '2. Модель' AND data->>'_row' = '75' LIMIT 1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        legacy_hint::recover(schema, row.as_ref(), template);
        Ok(())
    }

    /// Snapshot of `version` (`None` = active).
    ///
    /// # Errors
    /// Same as [`Store::form_schema`].
    pub async fn snapshot(&self, version: Option<i64>) -> Result<Snapshot, CatalogError> {
        let id = self.resolve(version).await?;
        let rows: Vec<(String, Value)> = sqlx::query_as(
            "SELECT table_name, data FROM catalog_rows \
             WHERE version_id = $1 ORDER BY table_name, row_no",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let mut tables: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (name, data) in rows {
            tables.entry(name).or_default().push(data);
        }
        Ok(Snapshot {
            version: id,
            tables,
        })
    }

    /// Replaces the single PAT matrix document.
    ///
    /// # Errors
    /// `InvalidData` if `data` is not a JSON object, or a database failure.
    pub async fn replace_matrix(&self, source: &str, data: Value) -> Result<(), CatalogError> {
        if !data.is_object() {
            return Err(CatalogError::InvalidData("matrix must be an object"));
        }
        sqlx::query(
            "INSERT INTO pat_matrix (id, source, data) VALUES (1, $1, $2) \
             ON CONFLICT (id) DO UPDATE \
             SET source = EXCLUDED.source, data = EXCLUDED.data, updated_at = now()",
        )
        .bind(source)
        .bind(data)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The PAT matrix.
    ///
    /// # Errors
    /// [`CatalogError::NoMatrix`] if none is loaded.
    pub async fn matrix(&self) -> Result<MatrixDoc, CatalogError> {
        let row: Option<(String, DateTime<Utc>, Value)> =
            sqlx::query_as("SELECT source, updated_at, data FROM pat_matrix WHERE id = 1")
                .fetch_optional(&self.pool)
                .await?;
        row.map(|(source, updated_at, data)| MatrixDoc {
            source,
            updated_at,
            data,
        })
        .ok_or(CatalogError::NoMatrix)
    }

    /// Resolves a requested version to an existing id; an explicit id never
    /// falls back to the active version.
    async fn resolve(&self, version: Option<i64>) -> Result<i64, CatalogError> {
        let Some(id) = version else {
            return Ok(self.active_version().await?.id);
        };
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM catalog_versions WHERE id = $1)")
                .bind(id)
                .fetch_one(&self.pool)
                .await?;
        if exists {
            Ok(id)
        } else {
            Err(CatalogError::VersionNotFound(id))
        }
    }
}
