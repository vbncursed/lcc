//! Small gRPC helpers every service needs.

use std::{convert::Infallible, future::Future, net::SocketAddr};

use anyhow::Context;
use chrono::{DateTime, Utc};
use prost_types::Timestamp;
use tonic::{Request, body::Body, server::NamedService, service::Routes, transport::Server};
use tower_service::Service;

use crate::{health::Health, meta::REQUEST_ID};

/// A protobuf timestamp of `t`. A leap-second nanosecond count is folded into
/// the second so the field never leaves `0..1_000_000_000`.
#[must_use]
pub fn to_timestamp(t: DateTime<Utc>) -> Timestamp {
    Timestamp {
        seconds: t.timestamp(),
        nanos: i32::try_from(t.timestamp_subsec_nanos() % 1_000_000_000).unwrap_or(0),
    }
}

/// A request carrying `message` and, when it parses as a header value, the
/// correlation id of the call being served.
#[must_use]
pub fn with_request_id<T>(message: T, request_id: Option<&str>) -> Request<T> {
    let mut request = Request::new(message);
    if let Some(id) = request_id.and_then(|id| id.parse().ok()) {
        request.metadata_mut().insert(REQUEST_ID, id);
    }
    request
}

/// Where one gRPC service lives: log name, gRPC and health listen addresses.
#[derive(Debug, Clone, Copy)]
pub struct Endpoints<'a> {
    pub name: &'a str,
    pub grpc: SocketAddr,
    pub health: SocketAddr,
}

async fn serve(
    at: Endpoints<'_>,
    routes: Routes,
    shutdown: impl Future<Output = ()>,
) -> anyhow::Result<()> {
    tracing::info!(grpc_addr = %at.grpc, health_addr = %at.health, "{} started", at.name);
    Server::builder()
        .trace_fn(crate::telemetry::grpc_span)
        .add_routes(routes)
        .serve_with_shutdown(at.grpc, shutdown)
        .await
        .context("gRPC server")
}

/// Runs one gRPC service: health server up at once, `/ready` only after
/// `build` has produced the service, torn down when `shutdown` completes.
///
/// # Errors
/// What `build` failed with, or the transport error that stopped the server.
pub async fn run<S>(
    at: Endpoints<'_>,
    build: impl Future<Output = anyhow::Result<S>>,
    shutdown: impl Future<Output = ()>,
) -> anyhow::Result<()>
where
    S: Service<http::Request<Body>, Error = Infallible>
        + NamedService
        + Clone
        + Send
        + Sync
        + 'static,
    S::Response: axum::response::IntoResponse,
    S::Future: Send + 'static,
{
    let health = Health::start(at.health);
    let service = build.await?;
    health.mark_ready();
    let outcome = serve(at, Routes::new(service), shutdown).await;
    health.stop();
    outcome?;
    tracing::info!("{} stopped", at.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn timestamp_keeps_seconds_and_nanos() {
        let t = Utc.timestamp_opt(1_700_000_000, 123_456_789).unwrap();
        let ts = to_timestamp(t);
        assert_eq!((ts.seconds, ts.nanos), (1_700_000_000, 123_456_789));
    }

    #[test]
    fn timestamp_nanos_stay_below_one_second_on_a_leap_second() {
        let t = Utc.timestamp_opt(1_483_228_799, 1_500_000_000).unwrap();
        assert_eq!(to_timestamp(t).nanos, 500_000_000);
    }

    #[test]
    fn request_id_is_copied_into_the_metadata_when_valid() {
        let r = with_request_id((), Some("abc-1"));
        assert_eq!(r.metadata().get(REQUEST_ID).unwrap(), "abc-1");
        assert!(
            with_request_id((), None)
                .metadata()
                .get(REQUEST_ID)
                .is_none()
        );
        assert!(
            with_request_id((), Some("bad\nid"))
                .metadata()
                .get(REQUEST_ID)
                .is_none()
        );
    }

    #[derive(Clone)]
    struct Fake;

    impl NamedService for Fake {
        const NAME: &'static str = "fake.Fake";
    }

    impl Service<http::Request<Body>> for Fake {
        type Response = http::Response<Body>;
        type Error = Infallible;
        type Future = std::future::Ready<Result<Self::Response, Infallible>>;

        fn poll_ready(
            &mut self,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Result<(), Infallible>> {
            std::task::Poll::Ready(Ok(()))
        }

        fn call(&mut self, _: http::Request<Body>) -> Self::Future {
            std::future::ready(Ok(http::Response::new(Body::empty())))
        }
    }

    fn free_addr() -> SocketAddr {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
    }

    async fn wait_status(addr: SocketAddr, code: &str) {
        for _ in 0..200 {
            let up = tokio::net::TcpStream::connect(addr).await.is_ok();
            if up
                && crate::health::status_line(addr, "/ready")
                    .await
                    .contains(code)
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("/ready never answered {code}");
    }

    fn endpoints() -> Endpoints<'static> {
        Endpoints {
            name: "fake",
            grpc: free_addr(),
            health: free_addr(),
        }
    }

    #[tokio::test]
    async fn ready_only_after_build_and_run_ends_ok_on_shutdown() {
        let at = endpoints();
        let (built_tx, built_rx) = tokio::sync::oneshot::channel::<()>();
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        let build = async {
            built_rx.await.unwrap();
            Ok(Fake)
        };
        let stop = async {
            stop_rx.await.unwrap();
        };
        let server = tokio::spawn(run(at, build, stop));

        wait_status(at.health, "503").await;
        built_tx.send(()).unwrap();
        wait_status(at.health, "200").await;
        stop_tx.send(()).unwrap();
        server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_failed_build_is_returned_and_the_server_never_starts() {
        let build = async { Err::<Fake, _>(anyhow::anyhow!("no database")) };
        let err = run(endpoints(), build, std::future::pending())
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "no database");
    }
}
