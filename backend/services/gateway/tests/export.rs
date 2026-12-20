//! `POST /api/v1/export`: binary response, error mapping, no snapshot access.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code

mod support;

use serde_json::Value;
use support::Harness;
use tonic::Status;

const URL: &str = "/api/v1/export";
const BODY: &str = r#"{"params":{"n1":"3"}}"#;
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn header<'a>(r: &'a support::Reply, name: &str) -> &'a str {
    r.headers.get(name).unwrap().to_str().unwrap()
}

#[tokio::test]
async fn export_requires_auth() {
    let h = Harness::new().await;
    let r = h.send("POST", URL, None, &[], Some(BODY)).await;
    assert_eq!(r.status, 401);
    assert_eq!(r.body["code"], "unauthenticated");
}

#[tokio::test]
async fn export_returns_xlsx_with_attachment_headers() {
    let h = Harness::new().await;
    let r = h
        .auth(
            "POST",
            URL,
            Some(r#"{"params":{"n1":"3"},"catalog_version":2}"#),
        )
        .await;
    assert_eq!(r.status, 200);
    assert!(r.raw.starts_with(b"PK"));
    assert_eq!(header(&r, "content-type"), XLSX);
    assert_eq!(
        header(&r, "content-disposition"),
        r#"attachment; filename="lcc-2026-10-26.xlsx""#
    );
    assert_eq!(header(&r, "cache-control"), "no-store");
    let seen = h.fakes.export.lock().unwrap();
    let seen = seen.as_ref().unwrap();
    assert_eq!(seen.msg.catalog_version, Some(2));
    assert_eq!(seen.user_id.as_deref(), Some(support::USER));
    assert!(seen.request_id.is_some());
}

#[tokio::test]
async fn export_validates_params_like_calc() {
    let h = Harness::new().await;
    for body in [r#"{"params":{"zzz":"1"}}"#, r#"{"params":{"ref":"x"}}"#, ""] {
        let r = h.auth("POST", URL, Some(body)).await;
        assert_eq!(r.status, 400, "{body}: {:?}", r.body);
        let c = h.auth("POST", "/api/v1/calc", Some(body)).await;
        assert_eq!(r.body, c.body, "{body}");
    }
    assert!(h.fakes.export.lock().unwrap().is_none());
}

#[tokio::test]
async fn export_maps_failed_precondition_to_generic_422() {
    let h = Harness::new().await;
    *h.fakes.export_error.lock().unwrap() =
        Some(Status::failed_precondition("secret upstream detail"));
    let r = h.auth("POST", URL, Some(BODY)).await;
    assert_eq!(r.status, 422);
    assert_eq!(r.body["code"], "failed_precondition");
    assert!(!r.body.to_string().contains("secret"), "{:?}", r.body);
}

#[tokio::test]
async fn export_maps_invalid_argument_to_400_with_field() {
    let h = Harness::new().await;
    *h.fakes.export_error.lock().unwrap() = Some(Status::invalid_argument(
        "invalid value of field n1: text cannot be written to the export file",
    ));
    let r = h.auth("POST", URL, Some(BODY)).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.body["code"], "invalid_argument");
    assert_eq!(r.body["details"]["field"], "n1");
}

#[tokio::test]
async fn export_maps_calc_unavailable_to_503() {
    let h = Harness::new().await;
    *h.fakes.export_error.lock().unwrap() = Some(Status::unavailable("secret upstream detail"));
    let r = h.auth("POST", URL, Some(BODY)).await;
    assert_eq!(r.status, 503);
    assert!(!r.body.to_string().contains("secret"));
    *h.fakes.export_error.lock().unwrap() = Some(Status::internal("secret upstream detail"));
    let r = h.auth("POST", URL, Some(BODY)).await;
    assert_eq!(r.status, 500);
    assert!(!r.body.to_string().contains("secret"));
}

#[tokio::test]
async fn export_body_larger_than_limit_is_413() {
    let h = Harness::new().await;
    let big = format!(r#"{{"params":{{"n1":"{}"}}}}"#, "9".repeat(1024 * 1024));
    let r = h.auth("POST", URL, Some(&big)).await;
    assert_eq!(r.status, 413);
    assert_eq!(r.body["code"], "payload_too_large");
}

#[tokio::test]
async fn export_sanitises_file_name_from_calc() {
    let h = Harness::new().await;
    for name in [
        "a\"\r\nSet-Cookie: x=1.xlsx",
        "../../etc/passwd",
        "a\\b.xlsx",
        "имя.xlsx",
        "",
    ] {
        let mut reply = support_reply();
        reply.file_name = name.into();
        *h.fakes.export_reply.lock().unwrap() = Some(reply);
        let r = h.auth("POST", URL, Some(BODY)).await;
        assert_eq!(r.status, 200, "{name:?}");
        assert_eq!(
            header(&r, "content-disposition"),
            r#"attachment; filename="lcc.xlsx""#,
            "{name:?}"
        );
        assert!(r.headers.get("set-cookie").is_none());
    }
}

fn support_reply() -> proto::calc::v1::ExportResponse {
    proto::calc::v1::ExportResponse {
        xlsx: b"PK".to_vec(),
        file_name: String::new(),
        catalog_version: 2,
        effective_params: None,
    }
}

#[tokio::test]
async fn export_never_calls_get_snapshot() {
    let h = Harness::new().await;
    h.auth("POST", URL, Some(BODY)).await;
    h.auth("POST", URL, Some(r#"{"params":{"zzz":"1"}}"#)).await;
    assert_eq!(
        h.fakes
            .snapshot_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}

#[tokio::test]
async fn openapi_documents_export_binary_response() {
    let h = Harness::new().await;
    let spec: Value = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let op = &spec["paths"]["/api/v1/export"]["post"];
    let ok = &op["responses"]["200"];
    let schema = &ok["content"][XLSX]["schema"];
    let schema = match schema["$ref"].as_str() {
        Some(r) => &spec["components"]["schemas"][r.rsplit('/').next().unwrap()],
        None => schema,
    };
    assert_eq!(schema["type"], "string");
    assert_eq!(schema["format"], "binary");
    assert!(ok["headers"]["Content-Disposition"].is_object());
    for code in ["400", "401", "413", "422", "500", "503"] {
        assert!(op["responses"][code].is_object(), "{code}");
    }
    assert!(op["security"].is_array());
}

#[tokio::test]
async fn export_records_download_with_user_and_params() {
    let h = Harness::new().await;
    let t = h.token_with_email("alice@x.y");
    let r = h
        .send(
            "POST",
            URL,
            Some(&t),
            &[],
            Some(r#"{"params":{"n1":"3"},"catalog_version":2}"#),
        )
        .await;
    assert_eq!(r.status, 200);
    let rec = h.fakes.downloads.recorded.lock().unwrap();
    let rec = rec.last().unwrap();
    assert_eq!(rec.user_id.as_deref(), Some(support::USER));
    assert_eq!(rec.msg.user_id, support::USER);
    assert_eq!(rec.msg.user_email, "alice@x.y");
    assert_eq!(rec.msg.catalog_version, 2);
    assert_eq!(rec.msg.file_name, "lcc-2026-10-26.xlsx");
    assert_eq!(rec.msg.file, r.raw);
    let params: Value = serde_json::from_str(&rec.msg.params_json).unwrap();
    assert!(
        params.as_object().is_some_and(|o| !o.is_empty()),
        "{params}"
    );
}

#[tokio::test]
async fn export_records_effective_values_even_without_submitted_params() {
    let h = Harness::new().await;
    let mut reply = support_reply();
    let snapshot = serde_json::json!({"region": "ХМАО", "series": ["1", "2"]});
    reply.effective_params = Some(proto::structs::to_struct(snapshot.as_object().unwrap()));
    *h.fakes.export_reply.lock().unwrap() = Some(reply);
    assert_eq!(
        h.auth("POST", URL, Some(r#"{"params":{}}"#)).await.status,
        200
    );
    let recorded = h.fakes.downloads.recorded.lock().unwrap();
    let actual: Value = serde_json::from_str(&recorded[0].msg.params_json).unwrap();
    assert_eq!(actual, snapshot);
}

#[tokio::test]
async fn journal_records_effective_p88_for_absent_and_legacy_input() {
    let h = Harness::new().await;
    let mut reply = support_reply();
    let snapshot = serde_json::json!({"p88": "Без учета ДТ"});
    reply.effective_params = Some(proto::structs::to_struct(snapshot.as_object().unwrap()));
    *h.fakes.export_reply.lock().unwrap() = Some(reply);
    for body in [r#"{"params":{}}"#, r#"{"params":{"p88":"С учетом ДТ"}}"#] {
        assert_eq!(h.auth("POST", URL, Some(body)).await.status, 200);
    }
    let recorded = h.fakes.downloads.recorded.lock().unwrap();
    assert_eq!(recorded.len(), 2);
    for record in recorded.iter() {
        let actual: Value = serde_json::from_str(&record.msg.params_json).unwrap();
        assert_eq!(actual, snapshot);
    }
}

#[tokio::test]
async fn export_falls_back_to_submitted_values_for_invalid_snapshot() {
    let h = Harness::new().await;
    let mut reply = support_reply();
    let snapshot = serde_json::json!({"region": {"nested": "bad"}});
    reply.effective_params = Some(proto::structs::to_struct(snapshot.as_object().unwrap()));
    *h.fakes.export_reply.lock().unwrap() = Some(reply);
    assert_eq!(h.auth("POST", URL, Some(BODY)).await.status, 200);
    let recorded = h.fakes.downloads.recorded.lock().unwrap();
    let actual: Value = serde_json::from_str(&recorded[0].msg.params_json).unwrap();
    assert_eq!(actual["n1"], "3");
}

#[tokio::test]
async fn export_falls_back_when_snapshot_is_valid_but_too_large() {
    let h = Harness::new().await;
    let mut reply = support_reply();
    let snapshot = serde_json::json!({"region": "x".repeat(proto::MAX_JOURNAL_PARAMS_BYTES)});
    reply.effective_params = Some(proto::structs::to_struct(snapshot.as_object().unwrap()));
    *h.fakes.export_reply.lock().unwrap() = Some(reply);
    let response = h.auth("POST", URL, Some(BODY)).await;
    assert_eq!(response.status, 200);
    let recorded = h.fakes.downloads.recorded.lock().unwrap();
    let actual: Value = serde_json::from_str(&recorded[0].msg.params_json).unwrap();
    assert_eq!(actual["n1"], "3");
}

#[tokio::test]
async fn export_records_user_id_when_token_has_no_email() {
    let h = Harness::new().await;
    h.auth("POST", URL, Some(BODY)).await;
    let rec = h.fakes.downloads.recorded.lock().unwrap();
    assert_eq!(rec[0].msg.user_email, support::USER);
}

#[tokio::test]
async fn export_succeeds_when_downloads_is_down() {
    let h = Harness::new().await;
    h.fakes
        .downloads
        .down
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let r = h.auth("POST", URL, Some(BODY)).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.raw, b"PK\x03\x04fake");
    assert!(h.fakes.downloads.recorded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn export_failure_records_nothing() {
    let h = Harness::new().await;
    *h.fakes.export_error.lock().unwrap() = Some(Status::internal("boom"));
    let r = h.auth("POST", URL, Some(BODY)).await;
    assert_eq!(r.status, 500);
    assert!(h.fakes.downloads.recorded.lock().unwrap().is_empty());
}
