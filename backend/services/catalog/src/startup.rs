//! Builds the gRPC service from the startup configuration.

use anyhow::Context;
use proto::catalog::v1::catalog_service_server::CatalogServiceServer;

use crate::{
    config::Config,
    service::{CatalogGrpc, MAX_MESSAGE_SIZE},
    store::Store,
};

/// Connects to the database, applies migrations and wraps the service.
///
/// # Errors
/// The database is unreachable, a migration fails or the ping is refused.
pub async fn build(cfg: &Config) -> anyhow::Result<CatalogServiceServer<CatalogGrpc>> {
    let store = Store::new(common::db::connect_pool(&cfg.database_url).await?);
    store.migrate().await.context("running migrations")?;
    store.ping().await.context("database ping")?;
    Ok(CatalogServiceServer::new(CatalogGrpc::new(store))
        .max_encoding_message_size(MAX_MESSAGE_SIZE))
}
