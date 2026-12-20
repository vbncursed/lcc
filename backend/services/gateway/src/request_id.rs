//! Request correlation id and identity-header hygiene.

use axum::{
    extract::Request,
    http::{HeaderValue, request::Parts},
    middleware::Next,
    response::Response,
};
use common::meta::{REQUEST_ID, USER_ID};
use tonic::metadata::MetadataValue;
use tracing::Instrument;
use uuid::Uuid;

use crate::errors::ApiError;

const MAX_LEN: usize = 128;

/// Correlation id of the current request.
#[derive(Clone, Debug)]
pub struct RequestId(pub String);

impl RequestId {
    fn generate() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    /// Wraps `msg` in a gRPC request carrying the id.
    pub fn request<T>(&self, msg: T) -> tonic::Request<T> {
        let mut req = tonic::Request::new(msg);
        req.set_timeout(crate::app::UPSTREAM_TIMEOUT);
        if let Ok(v) = MetadataValue::try_from(self.0.as_str()) {
            req.metadata_mut().insert(REQUEST_ID, v);
        }
        req
    }
}

fn is_sane(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_LEN && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// Middleware: strips client-supplied `x-user-id`, resolves the request id,
/// opens a tracing span and echoes the id in the response.
pub async fn layer(mut req: Request, next: Next) -> Response {
    req.headers_mut().remove(USER_ID);
    let id = req
        .headers()
        .get(REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .filter(|s| is_sane(s))
        .map_or_else(RequestId::generate, |s| RequestId(s.to_owned()));
    let span = tracing::info_span!(
        "http",
        request_id = %id.0,
        method = %req.method(),
        path = %req.uri().path()
    );
    let echo = HeaderValue::from_str(&id.0).ok();
    req.extensions_mut().insert(id);
    let mut resp = next.run(req).instrument(span).await;
    if let Some(v) = echo {
        resp.headers_mut().insert(REQUEST_ID, v);
    }
    resp
}

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for RequestId {
    type Rejection = ApiError;

    #[allow(clippy::unused_async_trait_impl)]
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        Ok(parts
            .extensions
            .get::<Self>()
            .cloned()
            .unwrap_or_else(Self::generate))
    }
}
