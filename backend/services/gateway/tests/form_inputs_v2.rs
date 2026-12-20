//! Client inputs against schema v2: assessments path and odd JSON shapes.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code

mod support;

use prost_types::value::Kind;
use serde_json::json;
use support::{Harness, Reply, USER, calc, error_field};

async fn create(h: &Harness, params: &str) -> Reply {
    let body = format!(r#"{{"title":"t","params":{params}}}"#);
    h.auth("POST", "/api/v1/assessments", Some(&body)).await
}

async fn update(h: &Harness, params: &str) -> Reply {
    let body = format!(r#"{{"title":"t","params":{params},"status":"draft"}}"#);
    h.auth("PUT", &format!("/api/v1/assessments/{USER}"), Some(&body))
        .await
}

#[tokio::test]
async fn create_assessment_rejects_reference_field_with_read_only() {
    let h = Harness::new().await;
    let r = create(&h, r#"{"ref":"x"}"#).await;
    assert_eq!(r.status, 400, "{:?}", r.body);
    assert_eq!(r.body["code"], "read_only");
    assert_eq!(error_field(&r), "ref");
    assert!(h.fakes.create.lock().unwrap().is_none());
}

#[tokio::test]
async fn update_assessment_rejects_reference_field_with_read_only() {
    let h = Harness::new().await;
    let r = update(&h, r#"{"ref":"x"}"#).await;
    assert_eq!(r.status, 400, "{:?}", r.body);
    assert_eq!(r.body["code"], "read_only");
    assert_eq!(error_field(&r), "ref");
    assert!(h.fakes.update.lock().unwrap().is_none());
}

#[tokio::test]
async fn create_assessment_normalises_series_shares() {
    let h = Harness::new().await;
    let r = create(&h, r#"{"ser":[0.10,"0.20",0,0,0,0,0,0,0,0.0]}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let seen = h.fakes.create.lock().unwrap().clone().unwrap();
    let got = seen.msg.params.unwrap().fields["ser"].kind.clone().unwrap();
    let Kind::ListValue(l) = got else { panic!() };
    let items: Vec<String> = l
        .values
        .iter()
        .map(|v| match v.kind.clone().unwrap() {
            Kind::StringValue(s) => s,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        items,
        ["0.1", "0.2", "0", "0", "0", "0", "0", "0", "0", "0"]
    );
}

#[tokio::test]
async fn null_value_for_scalar_field_is_400_on_that_field() {
    let h = Harness::new().await;
    for key in ["n1", "sel", "txt", "ovr", "ovc"] {
        let r = calc(&h, &format!(r#"{{"{key}":null}}"#)).await;
        assert_eq!(r.status, 400, "{key}: {:?}", r.body);
        assert_eq!(error_field(&r), &json!(key));
    }
    assert!(h.fakes.calc.lock().unwrap().is_none());
}

#[tokio::test]
async fn array_value_for_scalar_field_is_400() {
    let h = Harness::new().await;
    for key in ["n1", "sel", "txt", "ovc"] {
        let r = calc(&h, &format!(r#"{{"{key}":["a"]}}"#)).await;
        assert_eq!(r.status, 400, "{key}: {:?}", r.body);
        assert_eq!(error_field(&r), &json!(key));
    }
}

#[tokio::test]
async fn object_value_for_series_element_is_400() {
    let h = Harness::new().await;
    let r = calc(&h, r#"{"ser":[{"a":1},0,0,0,0,0,0,0,0,0]}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("ser")));
}

#[tokio::test]
async fn duplicate_keys_last_value_is_validated() {
    let h = Harness::new().await;
    // The last occurrence wins: a bad first value is forgotten ...
    let r = calc(&h, r#"{"n1":"abc","n1":2}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    assert_eq!(
        seen.msg.params.unwrap().fields["n1"].kind,
        Some(Kind::StringValue("2".into()))
    );
    // ... and a bad last value is reported.
    let r = calc(&h, r#"{"n1":2,"n1":"abc"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("n1")));
    // A duplicated reference key is still read-only.
    let r = calc(&h, r#"{"ref":"a","ref":"b"}"#).await;
    assert_eq!(r.body["code"], "read_only");
    assert_eq!(error_field(&r), "ref");
}
