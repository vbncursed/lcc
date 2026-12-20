//! Minimal HTTP health/readiness server.

use std::{
    io,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use axum::{Router, extract::State, http::StatusCode, routing::get};

async fn ready_handler(State(ready): State<Arc<AtomicBool>>) -> StatusCode {
    if ready.load(Ordering::Relaxed) {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

fn router(ready: Arc<AtomicBool>) -> Router {
    Router::new()
        .route("/health", get(|| async { StatusCode::OK }))
        .route("/ready", get(ready_handler))
        .with_state(ready)
}

/// Serves `/health` (always 200) and `/ready` (200 iff `ready`, else 503).
///
/// # Errors
/// Returns an error if binding or serving fails.
pub async fn serve(addr: SocketAddr, ready: Arc<AtomicBool>) -> io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, router(ready)).await
}

/// A running health server plus its readiness flag: the lifecycle every gRPC
/// service shares (not ready while starting and after shutdown begins).
pub struct Health {
    ready: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<io::Result<()>>,
}

impl Health {
    /// Starts serving on `addr`, not ready yet.
    #[must_use]
    pub fn start(addr: SocketAddr) -> Self {
        let ready = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(serve(addr, ready.clone()));
        Self { ready, task }
    }

    pub fn mark_ready(&self) {
        self.ready.store(true, Ordering::Relaxed);
    }

    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }

    /// Not ready any more; stops the server.
    pub fn stop(self) {
        self.ready.store(false, Ordering::Relaxed);
        self.task.abort();
    }
}

#[cfg(test)]
pub(crate) async fn status_line(addr: SocketAddr, path: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = String::new();
    s.read_to_string(&mut buf).await.unwrap();
    buf.lines().next().unwrap().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ready_follows_flag_and_health_always_ok() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let ready = Arc::new(AtomicBool::new(false));
        tokio::spawn(axum::serve(listener, router(ready.clone())).into_future());

        assert!(status_line(addr, "/health").await.contains("200"));
        assert!(status_line(addr, "/ready").await.contains("503"));
        ready.store(true, Ordering::Relaxed);
        assert!(status_line(addr, "/ready").await.contains("200"));
    }

    async fn finished(task: &tokio::task::AbortHandle) {
        while !task.is_finished() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    #[tokio::test]
    async fn lifecycle_is_not_ready_until_marked_and_stops_the_server() {
        let health = Health::start("127.0.0.1:0".parse().unwrap());
        assert!(!health.is_ready());
        health.mark_ready();
        assert!(health.is_ready());
        let (ready, task) = (health.ready.clone(), health.task.abort_handle());
        health.stop();
        assert!(!ready.load(Ordering::Relaxed));
        tokio::time::timeout(std::time::Duration::from_secs(2), finished(&task))
            .await
            .expect("health server still running after stop");
    }
}
