//! Model cache and calc service against an in-process fake catalog.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting)] // why: test code

#[path = "common/mod.rs"]
mod fixtures;

use std::sync::{Arc, atomic::Ordering};

use calc::{error::CalcError, model_cache::ModelCache, service::CalcServiceImpl};
use common::meta::REQUEST_ID;
use fixtures::{
    catalog::{FakeState, start},
    json_to_struct, mini_tables_with,
};
use proto::calc::v1::{CalculateRequest, CalculateResponse, calc_service_server::CalcService};
use serde_json::{Value, json};
use tonic::{Code, Request, Status};

async fn start_cache(versions: &[i64], active: i64) -> (Arc<FakeState>, ModelCache) {
    let (state, client) = start(versions, active).await;
    (state, ModelCache::new(client))
}

async fn start_service(versions: &[i64], active: i64) -> (Arc<FakeState>, CalcServiceImpl) {
    let (state, client) = start(versions, active).await;
    (state, CalcServiceImpl::new(ModelCache::new(client)))
}

#[allow(clippy::needless_pass_by_value)]
fn request(params: Value, version: Option<i64>) -> Request<CalculateRequest> {
    Request::new(CalculateRequest {
        params: Some(json_to_struct(&params)),
        catalog_version: version,
    })
}

/// A `Struct` back to JSON, to compare with `json!` literals.
fn to_json(s: &prost_types::Struct) -> Value {
    use prost_types::value::Kind;
    fn value(v: &prost_types::Value) -> Value {
        match v.kind.as_ref().unwrap() {
            Kind::NullValue(_) => Value::Null,
            Kind::BoolValue(b) => json!(b),
            Kind::NumberValue(n) => json!(n),
            Kind::StringValue(s) => json!(s),
            Kind::ListValue(l) => Value::Array(l.values.iter().map(value).collect()),
            Kind::StructValue(s) => to_json(s),
        }
    }
    Value::Object(
        s.fields
            .iter()
            .map(|(k, v)| (k.clone(), value(v)))
            .collect(),
    )
}

fn fields_of(resp: &CalculateResponse) -> Value {
    to_json(resp.fields.as_ref().unwrap())
}

#[tokio::test]
async fn cache_fetches_each_version_once() {
    let (state, cache) = start_cache(&[1, 2], 2).await;
    for _ in 0..3 {
        assert_eq!(cache.resolve(Some(1), None).await.unwrap().0, 1);
    }
    assert_eq!(cache.resolve(Some(2), None).await.unwrap().0, 2);
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn none_resolves_to_active_and_reports_version() {
    let (state, cache) = start_cache(&[1, 2], 2).await;
    assert_eq!(cache.resolve(None, None).await.unwrap().0, 2);
    // Active version is re-resolved on every call, snapshot is served from cache.
    assert_eq!(cache.resolve(None, None).await.unwrap().0, 2);
    assert_eq!(cache.resolve(Some(2), None).await.unwrap().0, 2);
    assert_eq!(state.active_calls.load(Ordering::SeqCst), 2);
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 1);

    // The active version moves: the new one is fetched, the old one stays cached.
    state.known.lock().unwrap().insert(3);
    state.active.store(3, Ordering::SeqCst);
    assert_eq!(cache.resolve(None, None).await.unwrap().0, 3);
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn missing_version_propagates_not_found() {
    let (_, cache) = start_cache(&[1], 1).await;
    let err = cache.get(Some(99), None).await.err().unwrap();
    let status = Status::from(err);
    assert_eq!(status.code(), Code::NotFound);
}

#[tokio::test]
async fn concurrent_requests_share_one_fetch() {
    let (state, cache) = start_cache(&[1], 1).await;
    state.delay_ms.store(100, Ordering::SeqCst);
    let cache = Arc::new(cache);
    let tasks: Vec<_> = (0..16)
        .map(|_| {
            let cache = cache.clone();
            tokio::spawn(async move { cache.resolve(Some(1), None).await.map(|r| r.0) })
        })
        .collect();
    for t in tasks {
        assert_eq!(t.await.unwrap().unwrap(), 1);
    }
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn failed_fetch_does_not_poison_cache() {
    let (state, cache) = start_cache(&[1], 1).await;
    state.fail_next_snapshot.store(true, Ordering::SeqCst);
    let status = Status::from(cache.get(Some(1), None).await.err().unwrap());
    assert_eq!(status.code(), Code::Unavailable);
    assert_eq!(cache.resolve(Some(1), None).await.unwrap().0, 1);
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn cache_is_bounded_and_evicts_least_recently_used() {
    let (state, cache) = start_cache(&[1, 2, 3], 3).await;
    cache.get(Some(1), None).await.unwrap();
    cache.get(Some(2), None).await.unwrap();
    cache.get(Some(1), None).await.unwrap(); // refresh 1; LRU is now 2
    cache.get(Some(3), None).await.unwrap(); // evicts 2
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 3);
    cache.get(Some(1), None).await.unwrap();
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 3);
    cache.get(Some(2), None).await.unwrap();
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn direct_calculate_fixes_p88() {
    let (state, svc) = start_service(&[1], 1).await;
    let mut tables = mini_tables_with("E37");
    let binding = tables
        .get_mut("__binding")
        .unwrap()
        .iter_mut()
        .find(|row| row["id"] == "p26")
        .unwrap();
    binding["id"] = json!("p88");
    *state.tables.lock().unwrap() = Some(tables);
    for params in [json!({}), json!({"p88": "С учетом ДТ"})] {
        let resp = svc
            .calculate(request(params, Some(1)))
            .await
            .unwrap()
            .into_inner();
        assert_eq!(fields_of(&resp)["p88"]["effective"], "Без учета ДТ");
        assert_eq!(fields_of(&resp)["p17"]["effective"], "Без учета ДТ!");
    }
}

#[tokio::test]
async fn calculate_returns_results_and_fields() {
    let (state, svc) = start_service(&[1], 1).await;
    let mut req = request(json!({"p37": "5"}), Some(1));
    req.metadata_mut()
        .insert(REQUEST_ID, "rid-42".parse().unwrap());
    let resp = svc.calculate(req).await.unwrap().into_inner();
    assert_eq!(resp.catalog_version, 1);
    let gpat = resp.gpat.clone().unwrap();
    // H5 = Данные!A1 + E37 = 30 + 5
    assert_eq!(gpat.capex, "35");
    assert_eq!(gpat.opex, "5");
    assert!(gpat.breakdown.is_empty());
    assert_eq!(resp.steel.clone().unwrap().capex, "70");
    let fields = fields_of(&resp);
    assert_eq!(fields["p37"], json!({"default": "20", "effective": "5"}));
    assert_eq!(fields["p25"], json!({"effective": "10"}));
    assert_eq!(fields["p17"], json!({"effective": "Север!"}));
    assert_eq!(
        state.last_request_id.lock().unwrap().as_deref(),
        Some("rid-42"),
        "request id is forwarded to the catalog"
    );
}

#[tokio::test]
async fn omitted_version_resolves_to_active_and_is_reported() {
    let (_, svc) = start_service(&[1, 2], 2).await;
    let resp = svc.calculate(request(json!({}), None)).await.unwrap();
    assert_eq!(resp.into_inner().catalog_version, 2);
    // No params at all is the workbook's own state.
    let resp = svc
        .calculate(Request::new(CalculateRequest::default()))
        .await;
    assert_eq!(resp.unwrap().into_inner().catalog_version, 2);
}

#[tokio::test]
async fn series_effective_is_a_list_in_fields() {
    let (_, svc) = start_service(&[1], 1).await;
    let two: Vec<_> = (0..10).map(|_| json!("2")).collect();
    let resp = svc
        .calculate(request(json!({"p50": two}), Some(1)))
        .await
        .unwrap()
        .into_inner();
    let fields = fields_of(&resp);
    assert_eq!(fields["p50"], json!({"effective": vec!["2"; 10]}));
    assert_eq!(resp.gpat.unwrap().lcc, "20");
}

#[tokio::test]
async fn numbers_bools_and_lists_in_params_are_accepted_as_json() {
    let (_, svc) = start_service(&[1], 1).await;
    // A JSON number reaches the model as a number (the gateway sends strings,
    // but the service must not break on number_value).
    let resp = svc
        .calculate(request(json!({"p25": 7.0}), Some(1)))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(fields_of(&resp)["p25"], json!({"effective": "7"}));
}

#[tokio::test]
async fn invalid_param_is_invalid_argument_with_field() {
    let (_, svc) = start_service(&[1], 1).await;
    let err = svc
        .calculate(request(json!({"p999": "1"}), Some(1)))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    assert!(err.message().contains("p999"), "{}", err.message());

    let err = svc
        .calculate(request(json!({"p17": "x"}), Some(1)))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    assert!(err.message().contains("p17"), "{}", err.message());
}

#[tokio::test]
async fn error_in_result_cell_is_failed_precondition_with_generic_message() {
    let (state, svc) = start_service(&[1], 1).await;
    *state.tables.lock().unwrap() = Some(mini_tables_with("1/0"));
    let err = svc
        .calculate(request(json!({}), Some(1)))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
    assert_eq!(
        err.message(),
        "the catalog model cannot be evaluated for these inputs"
    );
    assert!(!err.message().contains("H5"));
    assert!(!err.message().contains("#DIV/0!"));
}

#[tokio::test]
async fn unknown_catalog_version_is_not_found() {
    let (state, svc) = start_service(&[1], 1).await;
    let mut req = request(json!({}), Some(7));
    req.metadata_mut()
        .insert(REQUEST_ID, "rid-7".parse().unwrap());
    let err = svc.calculate(req).await.unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
    assert_eq!(
        state.last_request_id.lock().unwrap().as_deref(),
        Some("rid-7")
    );
}

#[tokio::test]
async fn concurrent_calculations_share_one_snapshot_fetch() {
    let (state, svc) = start_service(&[1], 1).await;
    state.delay_ms.store(100, Ordering::SeqCst);
    let svc = Arc::new(svc);
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let svc = svc.clone();
            tokio::spawn(async move { svc.calculate(request(json!({}), Some(1))).await })
        })
        .collect();
    for t in tasks {
        assert_eq!(t.await.unwrap().unwrap().into_inner().catalog_version, 1);
    }
    assert_eq!(state.snapshot_calls.load(Ordering::SeqCst), 1);
}

/// On a single-threaded runtime concurrent requests only complete if the
/// model work does not monopolise the runtime thread; they run on the
/// blocking pool.
#[tokio::test(flavor = "current_thread")]
async fn calculate_runs_off_the_async_runtime_threads() {
    let (_, svc) = start_service(&[1], 1).await;
    let svc = Arc::new(svc);
    // Warm the model so both requests below only calculate.
    svc.calculate(request(json!({}), Some(1))).await.unwrap();
    let ticks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let ticker = {
        let ticks = ticks.clone();
        tokio::spawn(async move {
            loop {
                ticks.fetch_add(1, Ordering::SeqCst);
                tokio::task::yield_now().await;
            }
        })
    };
    let (a, b) = tokio::join!(
        svc.calculate(request(json!({"p25": "1"}), Some(1))),
        svc.calculate(request(json!({"p25": "2"}), Some(1))),
    );
    ticker.abort();
    assert!(a.is_ok() && b.is_ok());
    assert!(
        ticks.load(Ordering::SeqCst) > 0,
        "the runtime thread stayed free while the model ran"
    );
}

#[test]
fn catalog_gap_maps_to_failed_precondition() {
    let status = Status::from(CalcError::CatalogGap("no norm for DN 100".into()));
    assert_eq!(status.code(), Code::FailedPrecondition);
}

#[tokio::test]
async fn server_rejects_requests_over_the_size_limit() {
    use proto::calc::v1::calc_service_client::CalcServiceClient;

    let (_, svc) = start_service(&[1], 1).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(svc.into_server())
            .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener)),
    );
    let mut client = CalcServiceClient::connect(format!("http://{addr}"))
        .await
        .unwrap();

    let ok = request(json!({"p37": "5"}), Some(1)).into_inner();
    client.calculate(ok).await.unwrap();

    let huge = "9".repeat(calc::service::MAX_REQUEST_SIZE + 1);
    let big = request(json!({ "p37": huge }), Some(1)).into_inner();
    let status = client.calculate(big).await.unwrap_err();
    assert_eq!(status.code(), Code::OutOfRange, "{status}");
}
