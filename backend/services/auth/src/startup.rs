//! Builds the gRPC service from the startup configuration.

use anyhow::Context;
use common::grpc::{self, Endpoints};
use proto::auth::v1::auth_service_server::AuthServiceServer;

use crate::{
    config::Config,
    hash_gate::{DEFAULT_WAIT, HashGate},
    service::AuthGrpc,
    sessions::Sessions,
    store::Store,
};

/// Connects to Postgres and Redis, applies migrations and creates the first
/// admin when the configuration names one.
///
/// # Errors
/// A dependency is unreachable, a migration or the bootstrap fails.
pub async fn build(cfg: Config) -> anyhow::Result<AuthGrpc> {
    let store = Store::new(common::db::connect_pool(&cfg.database_url).await?);
    store.migrate().await.context("running migrations")?;
    store.ping().await.context("database ping")?;
    let sessions = Sessions::connect(&cfg.redis_url, cfg.refresh_ttl_secs)
        .await
        .context("connecting to redis")?;
    let gate = HashGate::new(cfg.hash_permits, DEFAULT_WAIT);
    let service = AuthGrpc::with_gate(store, sessions, cfg.signer, gate)
        .context("initialising service")?
        .with_limits(cfg.limits);
    // The values are never logged.
    if let Some((email, password)) = cfg.admin {
        service
            .bootstrap_admin(&email, password)
            .await
            .context("bootstrapping first admin")?;
    }
    Ok(service)
}

/// Builds the service and serves it (with the health endpoint) until a shutdown signal.
///
/// # Errors
/// The service cannot be built or a listener fails.
pub async fn serve(cfg: Config) -> anyhow::Result<()> {
    let at = Endpoints {
        name: "auth",
        grpc: cfg.grpc_addr,
        health: cfg.health_addr,
    };
    let build = async { Ok(AuthServiceServer::new(build(cfg).await?)) };
    grpc::run(at, build, common::shutdown::signal()).await
}
