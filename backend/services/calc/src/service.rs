//! gRPC `CalcService`: resolves the model of a catalog version and calculates.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use common::meta::REQUEST_ID;
use prost::Message;
use proto::calc::v1::{
    CalculateRequest, CalculateResponse, ExportRequest, ExportResponse, VariantResult,
    calc_service_server::{CalcService, CalcServiceServer},
};
use serde_json::{Map, Value as Json};
use tokio::sync::Semaphore;
use tonic::{Request, Response, Status};

use crate::{
    convert::{effective_to_struct, fields_to_struct, params_to_json},
    error::CalcError,
    format::round_to_integer_string,
    model::{CalcFailure, CalcModel, FieldState, Variant},
    model_cache::ModelCache,
};

/// Largest request calc accepts. Requests are form parameters (the gateway
/// caps bodies at 1 MiB), unlike the big snapshots calc *receives* from
/// catalog (see `connect::MAX_MESSAGE_SIZE`), so tonic's 4 MiB default is
/// plenty and keeps a rogue peer from making calc buffer 256 MiB.
pub const MAX_REQUEST_SIZE: usize = 4 * 1024 * 1024;

/// How many export files are built at the same time. A build takes tens of
/// milliseconds of CPU and a few MiB; the cap keeps a burst of exports from
/// crowding out `Calculate` on the blocking pool.
pub const EXPORT_PERMITS: usize = 2;

/// Builds the file of one export; replaceable in tests.
pub type Exporter = Arc<
    dyn Fn(
            &CalcModel,
            &Map<String, Json>,
        )
            -> Result<(Vec<u8>, std::collections::BTreeMap<String, FieldState>), CalcFailure>
        + Send
        + Sync,
>;

/// gRPC front of the calculation logic.
pub struct CalcServiceImpl {
    cache: ModelCache,
    export_permits: Arc<Semaphore>,
    exporter: Exporter,
    clock: fn() -> SystemTime,
}

impl CalcServiceImpl {
    #[must_use]
    pub fn new(cache: ModelCache) -> Self {
        Self {
            cache,
            export_permits: Arc::new(Semaphore::new(EXPORT_PERMITS)),
            exporter: Arc::new(CalcModel::export_with_fields),
            clock: SystemTime::now,
        }
    }

    /// Replaces the export builder. Test support.
    #[doc(hidden)]
    #[must_use]
    pub fn with_exporter(mut self, exporter: Exporter) -> Self {
        self.exporter = exporter;
        self
    }

    /// Replaces the clock that dates the export file name. Test support.
    #[doc(hidden)]
    #[must_use]
    pub fn with_clock(mut self, clock: fn() -> SystemTime) -> Self {
        self.clock = clock;
        self
    }

    /// Wraps the service for tonic with the [`MAX_REQUEST_SIZE`] limit.
    #[must_use]
    pub fn into_server(self) -> CalcServiceServer<Self> {
        CalcServiceServer::new(self).max_decoding_message_size(MAX_REQUEST_SIZE)
    }
}

/// Result figures are shown as whole numbers, like on the Excel «Модель» sheet;
/// the model itself keeps full precision.
fn variant(v: Variant) -> VariantResult {
    let r = |s: String| round_to_integer_string(&s);
    VariantResult {
        capex: r(v.capex),
        capex_smr: r(v.capex_smr),
        capex_mtr: r(v.capex_mtr),
        opex: r(v.opex),
        other_expenses: r(v.other_expenses),
        other_income: r(v.other_income),
        taxes: r(v.taxes),
        profit_payments: r(v.profit_payments),
        lcc: r(v.lcc),
        lcc_d: r(v.lcc_d),
        breakdown: std::collections::HashMap::new(),
    }
}

/// `lcc-<YYYY-MM-DD>.xlsx` with the UTC date of `now`.
#[must_use]
pub fn export_file_name(now: SystemTime) -> String {
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, m, d) = civil_from_days(i64::try_from(secs / 86_400).unwrap_or(0));
    format!("lcc-{y:04}-{m:02}-{d:02}.xlsx")
}

/// Days since 1970-01-01 -> (year, month, day) in the proleptic Gregorian
/// calendar (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[tonic::async_trait]
impl CalcService for CalcServiceImpl {
    async fn calculate(
        &self,
        request: Request<CalculateRequest>,
    ) -> Result<Response<CalculateResponse>, Status> {
        let request_id = request
            .metadata()
            .get(REQUEST_ID)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let CalculateRequest {
            params,
            catalog_version,
        } = request.into_inner();
        let params = params_to_json(params.as_ref())?;
        // Resolve first so catalog errors (NOT_FOUND, unavailable) surface early.
        let (version, model) = self
            .cache
            .resolve(catalog_version, request_id.as_deref())
            .await?;
        // Formula evaluation is CPU bound: keep it off the async threads.
        let outcome = tokio::task::spawn_blocking(move || model.calculate(&params))
            .await
            .map_err(|e| CalcError::Internal(format!("calculation task: {e}")))??;
        Ok(Response::new(CalculateResponse {
            catalog_version: version,
            gpat: Some(variant(outcome.gpat)),
            steel: Some(variant(outcome.steel)),
            fields: Some(fields_to_struct(&outcome.fields)),
        }))
    }

    async fn export(
        &self,
        request: Request<ExportRequest>,
    ) -> Result<Response<ExportResponse>, Status> {
        let request_id = request
            .metadata()
            .get(REQUEST_ID)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let ExportRequest {
            params,
            catalog_version,
        } = request.into_inner();
        let params = params_to_json(params.as_ref())?;
        let (version, model) = self
            .cache
            .resolve(catalog_version, request_id.as_deref())
            .await?;
        // Wait for a slot before taking a blocking thread; the permit lives
        // until the build is finished.
        let permit = self
            .export_permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|e| CalcError::Internal(format!("export limiter closed: {e}")))?;
        let exporter = self.exporter.clone();
        let (xlsx, fields) = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            exporter(&model, &params)
        })
        .await
        .map_err(|e| CalcError::Internal(format!("export task: {e}")))??;
        Ok(Response::new(ExportResponse {
            xlsx,
            file_name: export_file_name((self.clock)()),
            catalog_version: version,
            effective_params: bounded_snapshot(effective_to_struct(&fields)),
        }))
    }
}

fn bounded_snapshot(snapshot: prost_types::Struct) -> Option<prost_types::Struct> {
    let json_size = proto::structs::from_struct(&snapshot)
        .ok()
        .and_then(|value| serde_json::to_vec(&value).ok())
        .map(|bytes| bytes.len());
    if snapshot.encoded_len() <= proto::MAX_EXPORT_SNAPSHOT_BYTES
        && json_size.is_some_and(|size| size <= proto::MAX_EXPORT_SNAPSHOT_BYTES)
    {
        Some(snapshot)
    } else {
        tracing::warn!("export effective parameters exceed journal limit");
        None
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use prost_types::{Value, value::Kind};

    fn snapshot(size: usize) -> prost_types::Struct {
        prost_types::Struct {
            fields: [(
                "field".to_owned(),
                Value {
                    kind: Some(Kind::StringValue("x".repeat(size))),
                },
            )]
            .into_iter()
            .collect(),
        }
    }

    #[test]
    fn snapshot_boundary_accounts_for_protobuf_and_json_overhead() {
        let limit = proto::MAX_EXPORT_SNAPSHOT_BYTES;
        let mut low = 0;
        let mut high = limit;
        while low < high {
            let mid = (low + high).div_ceil(2);
            if bounded_snapshot(snapshot(mid)).is_some() {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        assert!(bounded_snapshot(snapshot(low)).is_some());
        assert!(bounded_snapshot(snapshot(low + 1)).is_none());
    }
}
