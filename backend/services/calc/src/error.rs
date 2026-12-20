//! Calc errors and their mapping to gRPC statuses.

use thiserror::Error;
use tonic::{Code, Status};

/// Errors of the calculation service.
#[derive(Debug, Error)]
pub enum CalcError {
    /// The catalog does not cover the requested combination of params.
    #[error("catalog gap: {0}")]
    CatalogGap(String),
    /// A catalog call failed.
    #[error("catalog call failed: {0}")]
    Catalog(#[source] Status),
    /// A background task failed (panic or cancellation); details stay in the log.
    #[error("internal error: {0}")]
    Internal(String),
}

/// Why one calculation could not produce results.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CalcFailure {
    /// A request parameter cannot be applied to the model.
    #[error("invalid value of field {field}: {why}")]
    InvalidParam { field: String, why: String },
    /// A result cell evaluated to an error or to a non-number.
    #[error("{cell} evaluated to {error}: {detail}")]
    ModelError {
        cell: String,
        error: String,
        detail: String,
    },
    /// The catalog version has no export template.
    #[error("the catalog version has no export template")]
    NoExportTemplate,
    /// Building the export file failed in a way no input can cause (a
    /// broken template, a forbidden-content finding); details stay in the log.
    #[error("export failed: {0}")]
    Internal(String),
}

fn model_error(cell: &str, error: &str, detail: &str) -> Status {
    tracing::warn!(%cell, %error, %detail, "model produced an invalid result");
    Status::failed_precondition("the catalog model cannot be evaluated for these inputs")
}

fn no_export_template() -> Status {
    tracing::warn!("catalog version has no export template");
    Status::failed_precondition("export is not available for this catalog version")
}

fn internal(msg: &str, what: &str) -> Status {
    tracing::error!(%msg, "{what}");
    Status::internal("internal error")
}

impl From<CalcFailure> for Status {
    fn from(failure: CalcFailure) -> Self {
        match failure {
            CalcFailure::InvalidParam { field, why } => {
                Status::invalid_argument(format!("invalid value of field {field}: {why}"))
            }
            CalcFailure::ModelError {
                cell,
                error,
                detail,
            } => model_error(&cell, &error, &detail),
            CalcFailure::NoExportTemplate => no_export_template(),
            CalcFailure::Internal(msg) => internal(&msg, "export failed"),
        }
    }
}

fn catalog_gap(msg: &str) -> Status {
    tracing::warn!(%msg, "catalog gap");
    Status::failed_precondition("the catalog does not cover this request")
}

fn catalog_status(status: &Status) -> Status {
    match status.code() {
        // Meaningful to the caller: pass through with the catalog's text.
        Code::NotFound => Status::not_found(status.message()),
        Code::FailedPrecondition => Status::failed_precondition(status.message()),
        Code::Unavailable | Code::DeadlineExceeded | Code::Unknown | Code::Cancelled => {
            catalog_unavailable(status)
        }
        _ => catalog_failed(status),
    }
}

fn catalog_unavailable(status: &Status) -> Status {
    tracing::warn!(%status, "catalog unavailable");
    Status::unavailable("reference data is unavailable")
}

fn catalog_failed(status: &Status) -> Status {
    tracing::error!(%status, "catalog call failed");
    Status::internal("internal error")
}

impl From<CalcError> for Status {
    fn from(err: CalcError) -> Self {
        match err {
            CalcError::CatalogGap(msg) => catalog_gap(&msg),
            CalcError::Internal(msg) => internal(&msg, "internal error"),
            CalcError::Catalog(status) => catalog_status(&status),
        }
    }
}
