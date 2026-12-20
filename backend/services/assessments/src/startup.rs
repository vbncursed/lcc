//! Builds the gRPC service from the startup configuration.

use anyhow::Context;
use proto::assessments::v1::assessment_service_server::AssessmentServiceServer;

use crate::{config::Config, service::AssessmentsGrpc, store::Store};

/// Connects to the database, applies migrations and wraps the service.
///
/// # Errors
/// The database is unreachable, a migration fails, the ping is refused or an
/// upstream URL is invalid.
pub async fn build(cfg: &Config) -> anyhow::Result<AssessmentServiceServer<AssessmentsGrpc>> {
    let store = Store::new(common::db::connect_pool(&cfg.database_url).await?);
    store.migrate().await.context("running migrations")?;
    store.ping().await.context("database ping")?;
    let service = AssessmentsGrpc::connect(store, &cfg.calc_url, &cfg.catalog_url)
        .context("invalid CALC_URL or CATALOG_URL")?;
    Ok(AssessmentServiceServer::new(service))
}
