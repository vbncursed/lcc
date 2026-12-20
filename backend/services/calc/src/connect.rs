//! Catalog client: lazy connection and the two calls calc needs.

use common::grpc::with_request_id;
use proto::catalog::v1::{Snapshot, VersionRef, catalog_service_client::CatalogServiceClient};
use tonic::transport::Channel;

use crate::error::CalcError;

/// Snapshots can far exceed tonic's 4 MB default; matches the catalog server's
/// 256 MiB encoding limit.
pub const MAX_MESSAGE_SIZE: usize = 256 * 1024 * 1024;

/// Catalog client over a lazily connected channel.
pub type CatalogClient = CatalogServiceClient<Channel>;

/// Builds the catalog client without contacting it: the channel connects on
/// first use and reconnects by itself, so calc can start before catalog.
///
/// # Errors
/// Fails when `url` is not a valid URI.
pub fn connect_lazy(url: &str) -> Result<CatalogClient, tonic::codegen::http::uri::InvalidUri> {
    let channel = Channel::from_shared(url.to_owned())?.connect_lazy();
    Ok(CatalogServiceClient::new(channel).max_decoding_message_size(MAX_MESSAGE_SIZE))
}

/// Resolves the id of the active catalog version.
pub(crate) async fn active_version(
    client: &CatalogClient,
    request_id: Option<&str>,
) -> Result<i64, CalcError> {
    let mut client = client.clone();
    let version = client
        .get_active_version(with_request_id((), request_id))
        .await
        .map_err(CalcError::Catalog)?;
    Ok(version.into_inner().id)
}

/// Downloads the snapshot of `version`.
pub(crate) async fn fetch_snapshot(
    client: &CatalogClient,
    version: i64,
    request_id: Option<&str>,
) -> Result<Snapshot, CalcError> {
    tracing::info!(version, "fetching catalog snapshot");
    let mut client = client.clone();
    let snapshot = client
        .get_snapshot(with_request_id(
            VersionRef {
                version: Some(version),
            },
            request_id,
        ))
        .await
        .map_err(CalcError::Catalog)?;
    Ok(snapshot.into_inner())
}
