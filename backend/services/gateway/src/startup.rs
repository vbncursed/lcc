//! Wires the configuration into a running HTTP server.

use std::{future::Future, net::SocketAddr, sync::Arc};

use anyhow::Context;
use axum::Router;
use tokio::{net::TcpListener, task::JoinHandle};

use crate::{
    app::{self, Clients, Keys, Urls},
    auth,
    config::Config,
    sessions::RedisSessions,
};

/// Lazy gRPC clients of the five upstream services.
///
/// # Errors
/// An upstream URL is not a valid URI.
pub fn connect_clients(cfg: &Config) -> anyhow::Result<Clients> {
    Clients::connect_lazy(&Urls {
        auth: &cfg.auth_url,
        catalog: &cfg.catalog_url,
        calc: &cfg.calc_url,
        assessments: &cfg.assessments_url,
        downloads: &cfg.downloads_url,
    })
    .context("invalid upstream URL")
}

/// The router, plus the background task that fetches the token key (`/ready`
/// turns true once it has).
async fn build(cfg: Config) -> anyhow::Result<(Router, JoinHandle<()>)> {
    let clients = connect_clients(&cfg)?;
    let sessions = RedisSessions::connect(&cfg.redis_url)
        .await
        .context("connecting to redis")?;
    let keys = Keys::empty();
    let loader = tokio::spawn(auth::load_key(clients.auth.clone(), keys.clone()));
    let (router, _) = app::build(clients, keys, Arc::new(sessions), cfg.cookie);
    Ok((router, loader))
}

/// Serves `router` on `listener` until `shutdown` completes.
///
/// # Errors
/// The server stopped with an I/O error.
pub async fn serve(
    listener: TcpListener,
    router: Router,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await
    .context("HTTP server")
}

async fn bind(addr: SocketAddr) -> anyhow::Result<TcpListener> {
    let listener = TcpListener::bind(addr).await.context("bind HTTP_ADDR")?;
    tracing::info!(%addr, "gateway started");
    Ok(listener)
}

/// Runs the gateway until `shutdown` completes.
///
/// # Errors
/// Redis or the listen address is unavailable, or serving fails.
pub async fn run(
    cfg: Config,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let addr = cfg.http_addr;
    let (router, loader) = build(cfg).await?;
    let outcome = match bind(addr).await {
        Ok(listener) => serve(listener, router, shutdown).await,
        Err(e) => Err(e),
    };
    loader.abort();
    outcome?;
    tracing::info!("gateway stopped");
    Ok(())
}
