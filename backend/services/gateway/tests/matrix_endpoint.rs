//! `GET /api/v1/catalog/matrix`: the PAT applicability matrix.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code

mod support;

use gateway::convert::to_struct;
use proto::catalog::v1::Matrix;
use serde_json::{Value, json};
use support::Harness;
use tonic::Status;

const URL: &str = "/api/v1/catalog/matrix";

fn matrix(data: &Value) -> Matrix {
    let Value::Object(map) = data else { panic!() };
    Matrix {
        source: "МП_ПАТ.xlsx".into(),
        updated_at: Some(prost_types::Timestamp {
            seconds: 1_700_000_000,
            nanos: 0,
        }),
        data: Some(to_struct(map)),
    }
}

fn sample() -> Value {
    json!({"sheets": [{"id": "regions", "title": "Матрица", "blocks": [
        {"kind": "heading", "text": "Заголовок"},
        {"kind": "table", "header_rows": 1, "rows": [
            [{"text": "a", "colspan": 2}],
            [{"text": "b", "tone": "good"}, {"text": "c"}]
        ]},
        {"kind": "note", "text": "примечание"}
    ]}]})
}

async fn get_with(reply: Result<Matrix, Status>, role: &str) -> support::Reply {
    let h = Harness::new().await;
    *h.fakes.matrix.lock().unwrap() = Some(reply);
    let t = h.token_for(support::USER, role);
    h.send("GET", URL, Some(&t), &[], None).await
}

#[tokio::test]
async fn returns_matrix_for_user_role() {
    let r = get_with(Ok(matrix(&sample())), "user").await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(r.body["source"], "МП_ПАТ.xlsx");
    assert_eq!(r.body["updated_at"], "2023-11-14T22:13:20Z");
    let blocks = &r.body["sheets"][0]["blocks"];
    assert_eq!(blocks[0], json!({"kind": "heading", "text": "Заголовок"}));
    assert_eq!(blocks[1]["header_rows"], json!(1));
    assert_eq!(blocks[1]["rows"][0][0]["colspan"], json!(2));
    assert_eq!(blocks[1]["rows"][1][0]["tone"], "good");
    assert_eq!(blocks[2]["kind"], "note");
}

#[tokio::test]
async fn omits_unset_optional_keys() {
    let r = get_with(Ok(matrix(&sample())), "user").await;
    let table = &r.body["sheets"][0]["blocks"][1];
    assert!(table.get("caption").is_none(), "{table}");
    let cell = &table["rows"][1][1];
    for key in ["colspan", "rowspan", "tone"] {
        assert!(cell.get(key).is_none(), "{key} in {cell}");
    }
}

#[tokio::test]
async fn requires_token() {
    let h = Harness::new().await;
    let r = h.send("GET", URL, None, &[], None).await;
    assert_eq!(r.status, 401, "{:?}", r.body);
}

#[tokio::test]
async fn maps_missing_matrix_to_422() {
    let r = get_with(
        Err(Status::failed_precondition("матрица не загружена")),
        "user",
    )
    .await;
    assert_eq!(r.status, 422, "{:?}", r.body);
    assert_eq!(r.body["code"], "failed_precondition");
}

#[tokio::test]
async fn rejects_malformed_matrix_with_500() {
    let bad = json!({"sheets": [{"id": "x", "title": "t", "blocks": [{"kind": "secret-kind"}]}]});
    let r = get_with(Ok(matrix(&bad)), "user").await;
    assert_eq!(r.status, 500, "{:?}", r.body);
    assert_eq!(r.body["message"], "internal error");
    assert!(!r.body.to_string().contains("secret-kind"));
}
