//! Builds the gRPC service from the startup configuration.

use anyhow::Context;
use proto::calc::v1::calc_service_server::CalcServiceServer;

use crate::{
    config::Config, connect::connect_lazy, model_cache::ModelCache, service::CalcServiceImpl,
};

/// Lazy connection: calc starts without catalog. Readiness only means the
/// client is constructed and deliberately does not track catalog health, so
/// a catalog hiccup does not take calc out of rotation (requests fail with
/// UNAVAILABLE instead).
///
/// # Errors
/// `CATALOG_URL` is not a valid URI.
pub fn build(cfg: &Config) -> anyhow::Result<CalcServiceServer<CalcServiceImpl>> {
    let client = connect_lazy(&cfg.catalog_url).context("invalid CATALOG_URL")?;
    Ok(CalcServiceImpl::new(ModelCache::new(client)).into_server())
}
