//! Logging setup.

use tracing::Span;
use tracing_subscriber::{EnvFilter, fmt};

use crate::meta::REQUEST_ID;

/// Initializes JSON `tracing` output; level from `RUST_LOG` (default `info`).
///
/// Safe to call more than once; later calls are no-ops.
pub fn init(service: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let installed = fmt().json().with_env_filter(filter).try_init().is_ok();
    if installed {
        tracing::info!(service, "telemetry initialized");
    }
}

/// Longest request id kept in logs.
const MAX_REQUEST_ID_LEN: usize = 128;

/// Span for one inbound gRPC call, for `tonic::transport::Server::trace_fn`.
///
/// Records the `x-request-id` metadata value as `request_id` (or `-` when it
/// is missing, longer than 128 chars or not visible ASCII) and the call path,
/// so every log line emitted inside a handler carries the end-to-end id.
#[must_use]
pub fn grpc_span(req: &http::Request<()>) -> Span {
    let request_id = req
        .headers()
        .get(REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .filter(|v| {
            (1..=MAX_REQUEST_ID_LEN).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_graphic())
        })
        .unwrap_or("-");
    tracing::info_span!("grpc", request_id, path = req.uri().path())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tracing_subscriber::fmt::MakeWriter;

    use super::*;

    #[derive(Clone, Default)]
    struct Buf(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Buf {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            if let Ok(mut b) = self.0.lock() {
                b.extend_from_slice(data);
            }
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for Buf {
        type Writer = Buf;
        fn make_writer(&'a self) -> Buf {
            self.clone()
        }
    }

    /// Logs one line inside the span built for `header` and returns the output.
    fn logged_with(header: Option<&[u8]>) -> String {
        let buf = Buf::default();
        let subscriber = fmt().json().with_writer(buf.clone()).finish();
        tracing::subscriber::with_default(subscriber, || {
            let mut builder = http::Request::builder().uri("/lcc.auth.v1.AuthService/Login");
            if let Some(h) = header {
                builder = builder.header(REQUEST_ID, h);
            }
            let req = builder.body(()).unwrap_or_default();
            let _guard = grpc_span(&req).entered();
            tracing::info!("inside handler");
        });
        let bytes = buf.0.lock().map_or_default(|b| b.clone());
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn span_carries_request_id_and_path() {
        let out = logged_with(Some(b"rid-123"));
        assert!(out.contains(r#""request_id":"rid-123""#), "{out}");
        assert!(out.contains("/lcc.auth.v1.AuthService/Login"), "{out}");
    }

    #[test]
    fn missing_or_hostile_request_id_becomes_dash() {
        let long = "a".repeat(129);
        for header in [
            None,
            Some(&b"has space"[..]),
            Some(&b"caf\xc3\xa9"[..]),
            Some(long.as_bytes()),
        ] {
            let out = logged_with(header);
            assert!(out.contains(r#""request_id":"-""#), "{header:?}: {out}");
        }
        let ok = logged_with(Some("a".repeat(128).as_bytes()));
        assert!(!ok.contains(r#""request_id":"-""#), "{ok}");
    }
}
