//! Dev-only helpers (never a dependency of a shipped crate): start a Postgres or Redis test
//! container and return only once it really answers.
//!
//! Data lives in tmpfs, so a test container never leaves an anonymous volume behind (the images
//! declare their data directory as a volume) and never writes to the Docker disk.
//!
//! Docker Desktop publishes a port and opens the forwarder slightly after the container reports
//! ready, so right after `start()` the host port can be missing from `docker inspect`
//! (`PortNotExposed`) or the first connection can be cut (`Io`, e.g. `UnexpectedEof`). Those are
//! retried with a short backoff. A container whose port is still missing after `PORT_WAIT` is
//! dropped and started again (seen with a handful of containers under parallel load: waiting
//! longer never helped). Any other error, or running out of attempts, panics with the last error.
#![allow(clippy::expect_used)] // why: test support; a panic is the failure report

use std::{fmt::Debug, future::Future, time::Duration};

use sqlx::{Connection, PgConnection};
use testcontainers::{
    ContainerAsync, Image, ImageExt, TestcontainersError, core::Mount, runners::AsyncRunner,
};
use testcontainers_modules::{postgres::Postgres, redis::Redis};
use tokio::time::{Instant, sleep};

const CONNECT_DEADLINE: Duration = Duration::from_secs(20);
const PORT_WAIT: Duration = Duration::from_secs(6);
const START_ATTEMPTS: u32 = 3;
const FIRST_PAUSE: Duration = Duration::from_millis(50);
const MAX_PAUSE: Duration = Duration::from_millis(500);

/// Runs `op` until it succeeds; retries only errors `transient` accepts, until `deadline`.
async fn retry<T, E, F, Fut>(
    deadline: Duration,
    transient: fn(&E) -> bool,
    mut op: F,
) -> Result<T, E>
where
    E: Debug,
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let start = Instant::now();
    let mut pause = FIRST_PAUSE;
    loop {
        match op().await {
            Err(e) if transient(&e) && start.elapsed() < deadline => {
                sleep(pause).await;
                pause = (pause * 2).min(MAX_PAUSE);
            }
            done => return done,
        }
    }
}

/// A started container together with its published host port. A container that never gets the
/// port is dropped (and so removed) and a fresh one is started.
async fn started<I, Fut>(
    what: &str,
    internal: u16,
    mut start: impl FnMut() -> Fut,
) -> (ContainerAsync<I>, u16)
where
    I: Image,
    Fut: Future<Output = ContainerAsync<I>>,
{
    let mut attempt = 1;
    loop {
        let container = start().await;
        let port = retry(
            PORT_WAIT,
            |e: &TestcontainersError| matches!(e, TestcontainersError::PortNotExposed { .. }),
            || container.get_host_port_ipv4(internal),
        )
        .await;
        match port {
            Ok(port) => return (container, port),
            Err(e) if attempt < START_ATTEMPTS => {
                eprintln!("{what}: attempt {attempt}: {e:?}; starting a new container");
                attempt += 1;
            }
            Err(e) => panic!("{what}: no published port after {START_ATTEMPTS} attempts: {e:?}"),
        }
    }
}

/// Starts Postgres 18.7 and returns it with a URL that has already accepted a connection.
/// Keep the container alive for as long as the URL is used.
///
/// # Panics
/// If the container does not start, never gets its port or never accepts a connection.
pub async fn postgres() -> (ContainerAsync<Postgres>, String) {
    let (container, port) = started("postgres", 5432, || async {
        Postgres::default()
            .with_tag("18.7")
            .with_mount(Mount::tmpfs_mount("/var/lib/postgresql"))
            .start()
            .await
            .expect("start postgres")
    })
    .await;
    let url = format!("postgres://postgres:postgres@127.0.0.1:{port}/postgres");
    let probe = retry(
        CONNECT_DEADLINE,
        |e: &sqlx::Error| matches!(e, sqlx::Error::Io(_)),
        || PgConnection::connect(&url),
    )
    .await;
    match probe {
        Ok(conn) => drop(conn),
        Err(e) => panic!(
            "first postgres connection: {e:?}\n{}",
            diagnostics(&container).await
        ),
    }
    (container, url)
}

/// What the container says about itself, to explain a startup failure that waiting did not fix.
async fn diagnostics<I: Image>(container: &ContainerAsync<I>) -> String {
    let tail = |bytes: Vec<u8>| {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(15)..].join("\n")
    };
    let stderr = container.stderr_to_vec().await.map_or_default(tail);
    let stdout = container.stdout_to_vec().await.map_or_default(tail);
    format!(
        "container running: {:?}\n--- stderr tail ---\n{stderr}\n--- stdout tail ---\n{stdout}",
        container.is_running().await
    )
}

/// Starts Redis and returns it with its `redis://` URL.
///
/// # Panics
/// If the container does not start or never gets its port.
pub async fn redis() -> (ContainerAsync<Redis>, String) {
    let (container, port) = started("redis", 6379, || async {
        Redis::default()
            .with_tag("8.12.0")
            .with_mount(Mount::tmpfs_mount("/data"))
            .start()
            .await
            .expect("start redis")
    })
    .await;
    (container, format!("redis://127.0.0.1:{port}"))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[tokio::test]
    async fn postgres_answers_on_the_returned_url() {
        let (_container, url) = postgres().await;
        let mut conn = PgConnection::connect(&url).await.expect("connect");
        let one: i32 = sqlx::query_scalar("SELECT 1")
            .fetch_one(&mut conn)
            .await
            .expect("select");
        assert_eq!(one, 1);
    }

    #[tokio::test]
    async fn redis_url_names_the_published_port() {
        let (_container, url) = redis().await;
        let port = url.strip_prefix("redis://127.0.0.1:").expect("host");
        assert!(port.parse::<u16>().is_ok_and(|p| p > 0), "{url}");
    }

    fn flaky(call: u32) -> Result<u8, &'static str> {
        if call < 2 { Err("again") } else { Ok(7) }
    }

    #[tokio::test]
    async fn retries_transient_errors_then_succeeds() {
        let calls = AtomicU32::new(0);
        let attempt = || std::future::ready(flaky(calls.fetch_add(1, Ordering::SeqCst)));
        let got = retry(Duration::from_secs(5), |e: &&str| *e == "again", attempt).await;
        assert_eq!((got, calls.load(Ordering::SeqCst)), (Ok(7), 3));
    }

    fn boom(calls: &AtomicU32) -> std::future::Ready<Result<u8, &'static str>> {
        calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Err("boom"))
    }

    #[tokio::test]
    async fn real_errors_are_returned_at_once() {
        let calls = AtomicU32::new(0);
        let got = retry(
            Duration::from_secs(5),
            |e: &&str| *e == "again",
            || boom(&calls),
        )
        .await;
        assert_eq!((got, calls.load(Ordering::SeqCst)), (Err("boom"), 1));
    }

    #[tokio::test]
    async fn gives_up_at_the_deadline() {
        let got = retry(
            Duration::from_millis(120),
            |e: &&str| *e == "again",
            || async { Err::<u8, _>("again") },
        )
        .await;
        assert_eq!(got, Err("again"));
    }
}
