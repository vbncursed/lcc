//! Download errors and their mapping to gRPC statuses.

use thiserror::Error;
use tonic::Status;

/// Errors of the downloads service.
#[derive(Debug, Error)]
pub enum DownloadError {
    /// The request is malformed.
    #[error("{0}")]
    InvalidArgument(&'static str),
    /// The page or search text of a list request is out of range.
    #[error("{0}")]
    Paging(#[from] common::paging::PagingError),
    /// No such download.
    #[error("download not found")]
    NotFound,
    /// The record exists but its file expired or was removed.
    #[error("the stored file has expired")]
    FileGone,
    /// Database failure.
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// Migration failure.
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

impl From<DownloadError> for Status {
    fn from(err: DownloadError) -> Self {
        match err {
            DownloadError::InvalidArgument(_) | DownloadError::Paging(_) => {
                Status::invalid_argument(err.to_string())
            }
            DownloadError::NotFound => Status::not_found(err.to_string()),
            DownloadError::FileGone => Status::failed_precondition(err.to_string()),
            DownloadError::Db(_) | DownloadError::Migrate(_) => {
                tracing::error!(error = %err, "downloads internal error");
                Status::internal("internal error")
            }
        }
    }
}
