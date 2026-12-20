//! Bounded, single-flight cache of built workbook models.

use std::sync::Arc;

use proto::catalog::v1::Snapshot;
use tokio::sync::Semaphore;

use crate::{
    connect::{CatalogClient, active_version, fetch_snapshot},
    error::CalcError,
    lru_cells::Cells,
    model::CalcModel,
};

/// Models kept in memory (a built model is large); LRU beyond it.
pub const MAX_MODELS: usize = 2;

/// Fetch+build runs allowed at once. A build costs ~26 MB of fetch, ~130 ms
/// CPU and ~300 MB of memory, and `catalog_version` is caller-chosen, so
/// alternating versions must not start unbounded parallel builds.
pub const MAX_CONCURRENT_BUILDS: usize = 2;

/// Builds models from catalog snapshots and keeps the most recent two.
///
/// Concurrent callers of one uncached version share a single fetch and build
/// (per-version `OnceCell`); a failed build is not cached. The proto snapshot
/// is dropped as soon as the model is built. Building is CPU heavy and runs
/// on the blocking pool. At most [`MAX_CONCURRENT_BUILDS`] fetch+build runs
/// are in flight; further builds queue (the permit is never held while
/// calculating).
pub struct ModelCache {
    client: CatalogClient,
    builds: Semaphore,
    cells: Cells<Arc<CalcModel>>,
}

impl ModelCache {
    #[must_use]
    pub fn new(client: CatalogClient) -> Self {
        Self {
            client,
            builds: Semaphore::new(MAX_CONCURRENT_BUILDS),
            cells: Cells::new(MAX_MODELS),
        }
    }

    /// Returns the model of `version`, or of the active version for `None`
    /// (resolved on every call, then served by number).
    ///
    /// # Errors
    /// [`CalcError::Catalog`] when catalog fails, [`CalcError::CatalogGap`]
    /// when the snapshot holds no usable model.
    pub async fn get(
        &self,
        version: Option<i64>,
        request_id: Option<&str>,
    ) -> Result<Arc<CalcModel>, CalcError> {
        self.resolve(version, request_id).await.map(|(_, m)| m)
    }

    /// Like [`get`](Self::get), also returning the version actually used.
    ///
    /// # Errors
    /// See [`get`](Self::get).
    pub async fn resolve(
        &self,
        version: Option<i64>,
        request_id: Option<&str>,
    ) -> Result<(i64, Arc<CalcModel>), CalcError> {
        let version = match version {
            Some(v) => v,
            None => active_version(&self.client, request_id).await?,
        };
        let model = self
            .get_with_source(version, async {
                fetch_snapshot(&self.client, version, request_id)
                    .await
                    .map(Arc::new)
            })
            .await?;
        Ok((version, model))
    }

    /// Like [`get`](Self::get) for a known `version`, taking the snapshot
    /// from `source` (called only when the version is not cached). The
    /// snapshot is released right after the build.
    ///
    /// # Errors
    /// See [`get`](Self::get).
    pub async fn get_with_source<F>(
        &self,
        version: i64,
        source: F,
    ) -> Result<Arc<CalcModel>, CalcError>
    where
        F: Future<Output = Result<Arc<Snapshot>, CalcError>>,
    {
        let cell = self.cells.cell(version);
        let result = cell
            .get_or_try_init(|| async {
                // Held across fetch and build, released when the model is done.
                let _permit = self
                    .builds
                    .acquire()
                    .await
                    .map_err(|e| CalcError::Internal(format!("build limiter closed: {e}")))?;
                let snapshot = source.await?;
                build(snapshot).await
            })
            .await
            .cloned();
        if result.is_err() {
            self.cells.forget_if_empty(version, &cell);
        }
        result
    }
}

async fn build(snapshot: Arc<Snapshot>) -> Result<Arc<CalcModel>, CalcError> {
    let started = std::time::Instant::now();
    // The closure owns the snapshot and drops it when the build is done.
    let model = tokio::task::spawn_blocking(move || CalcModel::from_snapshot(&snapshot))
        .await
        .map_err(|e| CalcError::Internal(format!("model build task: {e}")))??;
    tracing::info!(elapsed_ms = started.elapsed().as_millis(), "model built");
    Ok(Arc::new(model))
}
