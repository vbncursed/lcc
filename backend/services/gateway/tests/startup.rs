//! `startup::run` and `startup::serve` with a real Redis and a real socket.
#![allow(clippy::unwrap_used)] // why: a test; a panic is the failure report

use std::net::SocketAddr;

use gateway::{config::Config, startup};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn config(redis_url: &str, http: SocketAddr, auth_url: &str) -> Config {
    Config::load(&|k| match k {
        "HTTP_ADDR" => Some(http.to_string()),
        "REDIS_URL" => Some(redis_url.to_owned()),
        "AUTH_URL" => Some(auth_url.to_owned()),
        "CATALOG_URL" | "CALC_URL" | "ASSESSMENTS_URL" | "DOWNLOADS_URL" => {
            Some("http://127.0.0.1:1".to_owned())
        }
        _ => None,
    })
    .unwrap()
}

fn free_addr() -> SocketAddr {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
}

async fn status_line(addr: SocketAddr, path: &str) -> Option<String> {
    let mut s = tokio::net::TcpStream::connect(addr).await.ok()?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).await.ok()?;
    let mut buf = String::new();
    s.read_to_string(&mut buf).await.ok()?;
    buf.lines().next().map(str::to_owned)
}

#[tokio::test]
async fn run_serves_until_shutdown_then_returns_ok() {
    let (_redis, url) = testkit::redis().await;
    let addr = free_addr();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let stop = async {
        stop_rx.await.unwrap();
    };
    let server = tokio::spawn(startup::run(config(&url, addr, "http://127.0.0.1:1"), stop));

    let mut health = None;
    for _ in 0..200 {
        health = status_line(addr, "/health").await;
        if health.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(health.unwrap().contains("200"));
    // The key was not fetched (auth is absent), so the gateway is not ready.
    assert!(status_line(addr, "/ready").await.unwrap().contains("503"));
    stop_tx.send(()).unwrap();
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn run_fails_when_redis_is_unreachable() {
    let cfg = config("redis://127.0.0.1:1", free_addr(), "http://127.0.0.1:1");
    let err = startup::run(cfg, std::future::pending()).await.unwrap_err();
    assert_eq!(err.to_string(), "connecting to redis");
}

#[tokio::test]
async fn an_invalid_upstream_url_is_named() {
    let cfg = config("redis://127.0.0.1:1", free_addr(), "not a uri");
    let err = startup::connect_clients(&cfg).err().unwrap();
    assert_eq!(err.to_string(), "invalid upstream URL");
}

#[tokio::test]
async fn run_fails_when_the_listen_address_is_taken() {
    let (_redis, url) = testkit::redis().await;
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let cfg = config(&url, taken.local_addr().unwrap(), "http://127.0.0.1:1");
    let err = startup::run(cfg, std::future::pending()).await.unwrap_err();
    assert_eq!(err.to_string(), "bind HTTP_ADDR");
}
