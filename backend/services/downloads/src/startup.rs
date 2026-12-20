//! Builds the gRPC service from the startup configuration.

use anyhow::Context;
use proto::downloads::v1::download_service_server::DownloadServiceServer;

use crate::{
    config::Config,
    purge::PURGE_EVERY,
    service::{DownloadsGrpc, MAX_MESSAGE_BYTES},
    store::Store,
};

/// Connects to the database, applies migrations and wraps the service.
///
/// # Errors
/// The database is unreachable, a migration fails or the ping is refused.
pub async fn build(cfg: &Config) -> anyhow::Result<DownloadServiceServer<DownloadsGrpc>> {
    let store = Store::new(common::db::connect_pool(&cfg.database_url).await?);
    store.migrate().await.context("running migrations")?;
    store.ping().await.context("database ping")?;
    Ok(DownloadServiceServer::new(
        DownloadsGrpc::new(store, cfg.file_retention_days).with_purge(PURGE_EVERY),
    )
    .max_decoding_message_size(MAX_MESSAGE_BYTES)
    .max_encoding_message_size(MAX_MESSAGE_BYTES))
}
