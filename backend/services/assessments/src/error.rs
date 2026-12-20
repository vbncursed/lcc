//! Assessment errors and their mapping to gRPC statuses.

use thiserror::Error;
use tonic::Status;

/// Errors of the assessments service.
#[derive(Debug, Error)]
pub enum AssessmentError {
    /// Caller identity is missing or malformed.
    #[error("missing or invalid x-user-id")]
    Unauthenticated,
    /// The request is malformed.
    #[error("{0}")]
    InvalidArgument(String),
    /// No such assessment for this caller (also for other users' ids).
    #[error("assessment not found")]
    NotFound,
    /// A concurrent writer created the same number first.
    #[error("concurrent modification, retry")]
    Conflict,
    /// The owner already has the maximum number of assessments.
    #[error("assessment limit reached ({0})")]
    QuotaExceeded(i64),
    /// An upstream service (calc/catalog) answered with an error.
    #[error("upstream: {0}")]
    Upstream(Status),
    /// Stored data has an unexpected shape.
    #[error("invalid stored data: {0}")]
    InvalidData(&'static str),
    /// Database failure.
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// Migration failure.
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

impl From<AssessmentError> for Status {
    fn from(err: AssessmentError) -> Self {
        match err {
            AssessmentError::Unauthenticated => Status::unauthenticated(err.to_string()),
            AssessmentError::InvalidArgument(_) => Status::invalid_argument(err.to_string()),
            AssessmentError::NotFound => Status::not_found(err.to_string()),
            AssessmentError::Conflict => Status::aborted(err.to_string()),
            AssessmentError::QuotaExceeded(_) => Status::failed_precondition(err.to_string()),
            AssessmentError::Upstream(status) => status,
            AssessmentError::InvalidData(_)
            | AssessmentError::Db(_)
            | AssessmentError::Migrate(_) => {
                tracing::error!(error = %err, "assessments internal error");
                Status::internal("internal error")
            }
        }
    }
}
