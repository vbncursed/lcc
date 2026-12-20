//! Uniform error body and gRPC status mapping.

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{Value, json};
use utoipa::ToSchema;

/// Error body returned by every endpoint.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ApiError)]
pub struct ErrorBody {
    /// Machine-readable `snake_case` code, e.g. `invalid_argument`.
    pub code: String,
    /// Human-readable text.
    pub message: String,
    /// Extra data, e.g. `{"field": "p16"}`; `null` when absent.
    pub details: Option<Value>,
}

/// An HTTP error: status plus [`ErrorBody`].
#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    body: ErrorBody,
    /// `Retry-After` seconds of a 429.
    retry_after: Option<u64>,
}

impl ApiError {
    fn new(status: StatusCode, code: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            body: ErrorBody {
                code: code.to_owned(),
                message: message.into(),
                details: None,
            },
            retry_after: None,
        }
    }

    /// 429 `rate_limited` with a `Retry-After` header.
    fn rate_limited(message: impl Into<String>, retry_after: Option<u64>) -> Self {
        let mut e = Self::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited", message);
        e.retry_after = retry_after;
        e
    }

    /// 400 without field details.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_argument", message)
    }

    /// 400 naming the offending form field in `details.field`.
    pub fn invalid_field(field: &str, message: impl Into<String>) -> Self {
        let mut e = Self::invalid(message);
        e.body.details = Some(json!({ "field": field }));
        e
    }

    /// 400 `read_only`: the form field is derived and cannot be set.
    #[must_use]
    pub fn read_only(field: &str) -> Self {
        let mut e = Self::new(
            StatusCode::BAD_REQUEST,
            "read_only",
            format!("field {field} is read-only"),
        );
        e.body.details = Some(json!({ "field": field }));
        e
    }

    /// 401.
    pub fn unauthenticated(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthenticated", message)
    }

    /// 403.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "forbidden", message)
    }

    /// 409 `conflict`: the request contradicts the current state.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", message)
    }

    /// 404.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", message)
    }

    /// 410 `gone`: the resource existed but is no longer available.
    pub fn gone(message: impl Into<String>) -> Self {
        Self::new(StatusCode::GONE, "gone", message)
    }

    /// 413.
    #[must_use]
    pub fn payload_too_large() -> Self {
        Self::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "payload_too_large",
            "request body exceeds 1 MiB",
        )
    }

    /// 503.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(StatusCode::SERVICE_UNAVAILABLE, "unavailable", message)
    }

    /// 500 with a generic message; the cause is only logged.
    #[must_use]
    pub fn internal(cause: &str) -> Self {
        tracing::error!(%cause, "internal error");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "internal error",
        )
    }

    /// 500 for a catalog form schema that cannot be used; the log line names
    /// the catalog version so operators can find the stale one. The client
    /// sees the same generic body as [`Self::internal`].
    #[must_use]
    pub fn schema_unusable(catalog_version: i64, error: &str) -> Self {
        tracing::error!(catalog_version, error, "form schema is unusable");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "internal error",
        )
    }

    /// HTTP status of this error.
    #[must_use]
    pub fn status(&self) -> StatusCode {
        self.status
    }
}

impl ApiError {
    /// Fixed mapping of the gRPC codes that need nothing but the message; `None` for the rest.
    fn from_code(code: tonic::Code, msg: String) -> Option<Self> {
        use tonic::Code;
        Some(match code {
            Code::InvalidArgument => Self::invalid(msg),
            Code::Unauthenticated => Self::unauthenticated(msg),
            Code::NotFound => Self::not_found(msg),
            Code::AlreadyExists => Self::new(StatusCode::CONFLICT, "already_exists", msg),
            Code::Aborted => Self::new(StatusCode::CONFLICT, "aborted", msg),
            Code::FailedPrecondition => {
                Self::new(StatusCode::UNPROCESSABLE_ENTITY, "failed_precondition", msg)
            }
            Code::Unimplemented => Self::new(
                StatusCode::NOT_IMPLEMENTED,
                "unimplemented",
                "not implemented",
            ),
            _ => return None,
        })
    }
}

/// Seconds from the `retry-after` metadata of a rate-limited reply.
fn retry_after(s: &tonic::Status) -> Option<u64> {
    s.metadata()
        .get(common::meta::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
}

impl From<tonic::Status> for ApiError {
    fn from(s: tonic::Status) -> Self {
        use tonic::Code;
        let msg = s.message().to_owned();
        match s.code() {
            Code::ResourceExhausted => Self::rate_limited(msg, retry_after(&s)),
            // Same set calc treats as "dependency unavailable"; includes the gateway's
            // own 15 s timeout.
            Code::Unavailable
            | Code::DeadlineExceeded
            | Code::Cancelled
            | Code::OutOfRange
            | Code::Unknown => {
                tracing::warn!(upstream = %s, "upstream unavailable");
                Self::unavailable("service temporarily unavailable")
            }
            code => Self::from_code(code, msg)
                .unwrap_or_else(|| Self::internal(&format!("upstream: {s}"))),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let retry = self.retry_after;
        let mut resp = (self.status, Json(self.body)).into_response();
        if let Some(v) = retry.and_then(|s| HeaderValue::from_str(&s.to_string()).ok()) {
            resp.headers_mut().insert(header::RETRY_AFTER, v);
        }
        resp
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::ApiError;

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Capture {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Capture {
        type Writer = Self;
        fn make_writer(&'a self) -> Self {
            self.clone()
        }
    }

    #[test]
    fn every_grpc_code_maps_to_its_status_and_code() {
        use tonic::{Code, Status};
        let cases = [
            (Code::InvalidArgument, 400, "invalid_argument"),
            (Code::Unauthenticated, 401, "unauthenticated"),
            (Code::NotFound, 404, "not_found"),
            (Code::AlreadyExists, 409, "already_exists"),
            (Code::Aborted, 409, "aborted"),
            (Code::FailedPrecondition, 422, "failed_precondition"),
            (Code::ResourceExhausted, 429, "rate_limited"),
            (Code::Unimplemented, 501, "unimplemented"),
            (Code::Unavailable, 503, "unavailable"),
            (Code::DeadlineExceeded, 503, "unavailable"),
            (Code::Unknown, 503, "unavailable"),
            (Code::Internal, 500, "internal"),
            (Code::PermissionDenied, 500, "internal"),
        ];
        for (code, status, name) in cases {
            let e = ApiError::from(Status::new(code, "m"));
            assert_eq!(
                (e.status().as_u16(), e.body.code.as_str()),
                (status, name),
                "{code:?}"
            );
        }
    }

    #[test]
    fn rate_limited_reads_retry_after_metadata() {
        let mut s = tonic::Status::resource_exhausted("slow down");
        s.metadata_mut()
            .insert(common::meta::RETRY_AFTER, "7".parse().unwrap());
        assert_eq!(ApiError::from(s).retry_after, Some(7));
        let bare = tonic::Status::resource_exhausted("slow down");
        assert_eq!(ApiError::from(bare).retry_after, None);
    }

    #[test]
    fn schema_error_log_names_the_catalog_version() {
        let cap = Capture::default();
        let sub = tracing_subscriber::fmt()
            .with_writer(cap.clone())
            .with_ansi(false)
            .finish();
        let err = tracing::subscriber::with_default(sub, || {
            ApiError::schema_unusable(41, "unsupported form schema version None (expected 2)")
        });
        let log = String::from_utf8(cap.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("catalog_version=41"), "{log}");
        assert!(log.contains("unsupported form schema version"), "{log}");
        // The client-visible body stays generic.
        assert_eq!(err.status(), axum::http::StatusCode::INTERNAL_SERVER_ERROR);
    }
}
