//! The `Export` RPC against an in-process fake catalog.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting)] // why: test code

mod common;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, UNIX_EPOCH};

use calc::{
    model::CalcFailure,
    model_cache::ModelCache,
    service::{CalcServiceImpl, EXPORT_PERMITS, export_file_name},
};
use common::{catalog::start, export, json_to_struct};
use proto::calc::v1::{ExportRequest, calc_service_server::CalcService};
use serde_json::{Value, json};
use tonic::{Code, Request};

fn request(params: &Value) -> Request<ExportRequest> {
    Request::new(ExportRequest {
        params: Some(json_to_struct(params)),
        catalog_version: Some(1),
    })
}

async fn service() -> (Arc<common::catalog::FakeState>, CalcServiceImpl) {
    let (state, client) = start(&[1], 1).await;
    *state.tables.lock().unwrap() = Some(export::tables());
    (state, CalcServiceImpl::new(ModelCache::new(client)))
}

#[test]
fn file_name_carries_the_utc_date() {
    let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
    assert_eq!(export_file_name(at(1_792_972_799)), "lcc-2026-10-25.xlsx");
    assert_eq!(export_file_name(at(1_792_972_800)), "lcc-2026-10-26.xlsx");
    assert_eq!(export_file_name(at(1_793_059_199)), "lcc-2026-10-26.xlsx");
    assert_eq!(export_file_name(at(1_709_164_800)), "lcc-2024-02-29.xlsx");
    assert_eq!(export_file_name(at(0)), "lcc-1970-01-01.xlsx");
}

#[test]
fn file_name_follows_the_gregorian_calendar_across_leap_rules() {
    let days = [
        ("1970-01-31", 2_592_000),
        ("1970-12-31", 31_449_600),
        ("1999-12-31", 946_598_400),
        ("2000-01-01", 946_684_800),
        ("2000-02-28", 951_696_000),
        ("2000-02-29", 951_782_400),
        ("2000-03-01", 951_868_800),
        ("2000-12-31", 978_220_800),
        ("2001-03-01", 983_404_800),
        ("2024-03-01", 1_709_251_200),
        ("2024-12-31", 1_735_603_200),
        ("2026-10-29", 1_793_232_000),
        ("2100-02-28", 4_107_456_000),
        ("2100-03-01", 4_107_542_400),
        ("2100-12-31", 4_133_894_400),
        ("2399-12-31", 13_569_379_200),
        ("2400-02-29", 13_574_563_200),
        ("2400-03-01", 13_574_649_600),
        ("2400-12-31", 13_601_001_600),
    ];
    for (date, secs) in days {
        let name = export_file_name(UNIX_EPOCH + Duration::from_secs(secs));
        assert_eq!(name, format!("lcc-{date}.xlsx"));
    }
}

#[tokio::test]
async fn export_returns_the_file_its_name_and_version() {
    let (_, svc) = service().await;
    let svc = svc.with_clock(|| UNIX_EPOCH + Duration::from_secs(1_793_059_199));
    let resp = svc
        .export(request(&json!({"p25": "3.5"})))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(resp.catalog_version, 1);
    assert_eq!(resp.file_name, "lcc-2026-10-26.xlsx");
    assert_eq!(&resp.xlsx[..2], b"PK");
    let parts = common::xlsx_read::read_package(&resp.xlsx);
    assert!(parts.contains_key("xl/workbook.xml"));
}

#[tokio::test]
async fn export_effective_params_contain_fixed_p88() {
    use prost_types::value::Kind;
    let (state, svc) = service().await;
    let mut tables = export::tables();
    let binding = tables
        .get_mut("__binding")
        .unwrap()
        .iter_mut()
        .find(|row| row["id"] == "p26")
        .unwrap();
    binding["id"] = json!("p88");
    *state.tables.lock().unwrap() = Some(tables);
    for params in [json!({}), json!({"p88": "С учетом ДТ"})] {
        let response = svc.export(request(&params)).await.unwrap().into_inner();
        let snapshot = response.effective_params.unwrap();
        assert_eq!(
            snapshot.fields["p88"].kind,
            Some(Kind::StringValue("Без учета ДТ".into()))
        );
        let parts = common::xlsx_read::read_package(&response.xlsx);
        let strings = common::xlsx_read::shared_strings(&parts);
        let cells = common::xlsx_read::cells(&parts, "xl/worksheets/sheet4.xml");
        assert_eq!(
            cells["C26"].value(&strings),
            common::xlsx_read::Val::Text("Без учета ДТ".into())
        );
    }
}

#[tokio::test]
async fn oversized_snapshot_does_not_block_the_workbook() {
    use calc::model::{FieldState, FieldValue};
    let (_, svc) = service().await;
    let svc = svc.with_exporter(Arc::new(|_, _| {
        let fields = [(
            "p25".into(),
            FieldState {
                default: None,
                effective: Some(FieldValue::one(
                    "x".repeat(proto::MAX_EXPORT_SNAPSHOT_BYTES),
                )),
                hint: None,
            },
        )]
        .into_iter()
        .collect();
        Ok((b"PK".to_vec(), fields))
    }));
    let response = svc.export(request(&json!({}))).await.unwrap().into_inner();
    assert_eq!(response.xlsx, b"PK");
    assert!(response.effective_params.is_none());
}

#[tokio::test]
async fn export_unknown_field_is_invalid_argument() {
    let (_, svc) = service().await;
    let err = svc
        .export(request(&json!({"nope": "1"})))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    assert!(err.message().contains("nope"));
}

#[tokio::test]
async fn export_user_text_that_cannot_be_written_is_invalid_argument_naming_the_field() {
    let (_, svc) = service().await;
    let err = svc
        .export(request(&json!({"p26": "http://capex.test/a"})))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
    assert!(err.message().contains("p26"), "{}", err.message());
    assert!(!err.message().contains("capex"), "{}", err.message());
}

#[tokio::test]
async fn export_without_template_is_failed_precondition_with_generic_message() {
    let (state, client) = start(&[1], 1).await;
    let _ = state; // the default mini tables have no export template
    let svc = CalcServiceImpl::new(ModelCache::new(client));
    let err = svc.export(request(&json!({}))).await.unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
    assert_eq!(
        err.message(),
        "export is not available for this catalog version"
    );
}

#[tokio::test]
async fn export_model_error_is_failed_precondition_with_generic_message() {
    let (state, svc) = service().await;
    *state.tables.lock().unwrap() = Some(export::tables_with("1/0"));
    let err = svc.export(request(&json!({}))).await.unwrap_err();
    assert_eq!(err.code(), Code::FailedPrecondition);
    assert_eq!(
        err.message(),
        "the catalog model cannot be evaluated for these inputs"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn export_builds_are_limited() {
    let (_, svc) = service().await;
    let (now, peak) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (n, p) = (now.clone(), peak.clone());
    let svc = Arc::new(svc.with_exporter(Arc::new(move |_, _| {
        let current = n.fetch_add(1, Ordering::SeqCst) + 1;
        p.fetch_max(current, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(60));
        n.fetch_sub(1, Ordering::SeqCst);
        Ok::<_, CalcFailure>((vec![1, 2, 3], std::collections::BTreeMap::default()))
    })));
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let svc = svc.clone();
            tokio::spawn(async move { svc.export(request(&json!({}))).await })
        })
        .collect();
    for t in tasks {
        assert_eq!(t.await.unwrap().unwrap().into_inner().xlsx, vec![1, 2, 3]);
    }
    let peak = peak.load(Ordering::SeqCst);
    assert!(
        (1..=EXPORT_PERMITS).contains(&peak),
        "peak concurrent builds {peak}"
    );
    assert_eq!(peak, 2, "two builds do run side by side");
    assert_eq!(now.load(Ordering::SeqCst), 0);
}

/// The build runs on a blocking-pool thread, not on the runtime thread.
#[tokio::test(flavor = "current_thread")]
async fn export_runs_off_the_async_runtime_threads() {
    let (_, svc) = service().await;
    let seen = Arc::new(std::sync::Mutex::new(None));
    let s = seen.clone();
    let svc = svc.with_exporter(Arc::new(move |_, _| {
        *s.lock().unwrap() = Some(std::thread::current().id());
        Ok((vec![0], std::collections::BTreeMap::default()))
    }));
    svc.export(request(&json!({}))).await.unwrap();
    let build = seen.lock().unwrap().expect("exporter ran");
    assert_ne!(build, std::thread::current().id());
}
