//! Catalog errors and their mapping to gRPC statuses.

use thiserror::Error;
use tonic::Status;

/// Errors of the catalog store.
#[derive(Debug, Error)]
pub enum CatalogError {
    /// The requested version does not exist.
    #[error("catalog version {0} not found")]
    VersionNotFound(i64),
    /// The active version was requested but none is active.
    #[error("no active catalog version")]
    NoActiveVersion,
    /// No PAT matrix has been loaded yet.
    #[error("no matrix loaded")]
    NoMatrix,
    /// Stored or supplied data has an unexpected shape.
    #[error("invalid catalog data: {0}")]
    InvalidData(&'static str),
    /// Database failure.
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// Migration failure.
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

impl From<CatalogError> for Status {
    fn from(err: CatalogError) -> Self {
        match &err {
            CatalogError::VersionNotFound(_) => Status::not_found(err.to_string()),
            CatalogError::NoActiveVersion | CatalogError::NoMatrix => {
                Status::failed_precondition(err.to_string())
            }
            CatalogError::InvalidData(_) | CatalogError::Db(_) | CatalogError::Migrate(_) => {
                tracing::error!(error = %err, "catalog internal error");
                Status::internal("internal error")
            }
        }
    }
}
