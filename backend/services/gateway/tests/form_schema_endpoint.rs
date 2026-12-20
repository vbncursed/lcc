//! `GET /api/v1/catalog/form-schema`: typed schema v2 response.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code

mod support;

use gateway::convert::{from_struct, to_struct};
use serde_json::{Value, json};
use support::Harness;

const URL: &str = "/api/v1/catalog/form-schema";

fn by_id<'a>(fields: &'a [Value], id: &str) -> &'a Value {
    fields.iter().find(|f| f["id"] == id).unwrap()
}

#[tokio::test]
async fn form_schema_endpoint_returns_typed_fields() {
    let h = Harness::new().await;
    let r = h.auth("GET", URL, None).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let schema = &r.body["schema"];
    assert_eq!(schema["schema_version"], json!(2));
    let fields = schema["fields"].as_array().unwrap();

    let sel = by_id(fields, "sel");
    assert_eq!(sel["mode"], "input");
    assert_eq!(sel["kind"], "select");
    assert_eq!(sel["options"], json!(["a", "b"]));
    assert_eq!(sel["initial"], "a");
    assert_eq!(sel["advanced"], false);
    assert!(
        sel["row"].is_u64(),
        "row must be an integer: {}",
        sel["row"]
    );
    assert_eq!(sel["row"], json!(1));
    assert!(sel["options_by"].is_null());

    let q2 = by_id(fields, "q2");
    assert_eq!(q2["options_by"]["depends_on"], "q1");
    assert_eq!(q2["options_by"]["map"], json!({"x": ["1"]}));

    let rf = by_id(fields, "ref");
    assert_eq!(rf["mode"], "reference");
    assert_eq!(
        (rf["derived"].as_bool(), rf["initial"].is_null()),
        (Some(true), true)
    );
    let ovr = by_id(fields, "ovr");
    assert_eq!(ovr["mode"], "override");
    assert_eq!(
        (ovr["derived"].as_bool(), ovr["initial"].is_null()),
        (Some(true), true)
    );
    let ovc = by_id(fields, "ovc");
    assert_eq!(
        (ovc["derived"].as_bool(), &ovc["initial"]),
        (Some(false), &json!("5"))
    );
    assert_eq!(sel["derived"], false);

    let ser = by_id(fields, "ser");
    assert_eq!(ser["mode"], "series");
    assert_eq!(ser["advanced"], true);
    assert_eq!(ser["initial"], json!(vec!["0.1"; 10]));
}

async fn with_schema(patch: impl FnOnce(&mut Value)) -> support::Reply {
    let h = Harness::new().await;
    let mut schema = from_struct(&support::form_schema()).unwrap();
    patch(&mut schema);
    let Value::Object(map) = schema else { panic!() };
    *h.fakes.schema.lock().unwrap() = Some(to_struct(&map));
    h.auth("GET", URL, None).await
}

fn assert_internal(r: &support::Reply) {
    assert_eq!(r.status, 500, "{:?}", r.body);
    assert_eq!(r.body["code"], "internal");
    assert_eq!(r.body["message"], "internal error");
}

#[tokio::test]
async fn form_schema_with_unknown_mode_is_500() {
    let r = with_schema(|s| s["fields"][0]["mode"] = json!("sideways")).await;
    assert_internal(&r);
}

#[tokio::test]
async fn form_schema_without_derived_flag_is_500() {
    let r = with_schema(|s| {
        s["fields"][0].as_object_mut().unwrap().remove("derived");
    })
    .await;
    assert_internal(&r);
}

#[tokio::test]
async fn form_schema_without_initial_key_is_accepted() {
    let r = with_schema(|s| {
        let i = s["fields"]
            .as_array()
            .unwrap()
            .iter()
            .position(|f| f["id"] == "ref")
            .unwrap();
        s["fields"][i].as_object_mut().unwrap().remove("initial");
    })
    .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
}

#[tokio::test]
async fn schema_forwards_optional_reference_value_maps() {
    let r = with_schema(|s| {
        s["fields"][0]["value_by"] = json!({"depends_on": "p22", "map": {"Газ": "до 60°C"}});
    })
    .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let fields = r.body["schema"]["fields"].as_array().unwrap();
    assert_eq!(fields[0]["value_by"]["depends_on"], "p22");
    assert_eq!(fields[0]["value_by"]["map"]["Газ"], "до 60°C");
    assert!(fields[1]["value_by"].is_null());
}

#[tokio::test]
async fn legacy_year_schema_becomes_a_select_without_rewriting_the_initial_value() {
    for initial in ["1.0", "36"] {
        let r = with_schema(|s| {
            let fields = s["fields"].as_array_mut().unwrap();
            let number = fields.iter().position(|f| f["id"] == "n1").unwrap();
            fields[number]["id"] = json!("p113");
            fields[number]["initial"] = json!(initial);
            let steel = fields.iter().position(|f| f["id"] == "sel").unwrap();
            fields[steel]["id"] = json!("p126");
        })
        .await;
        assert_eq!(r.status, 200, "{:?}", r.body);
        let fields = r.body["schema"]["fields"].as_array().unwrap();
        let year = by_id(fields, "p113");
        assert_eq!(year["kind"], "select");
        assert_eq!(
            year["options"],
            json!((1..=35).map(|n| n.to_string()).collect::<Vec<_>>())
        );
        assert_eq!(year["initial"], initial);
        assert_eq!(by_id(fields, "p126")["options"], json!(["a", "b"]));
    }
}

#[tokio::test]
async fn old_hints_are_suppressed_and_new_hints_are_forwarded() {
    let r = with_schema(|s| {
        s["fields"][0]["id"] = json!("p22");
        s["fields"][0]["hint"] = json!("устаревший кэш");
        s["fields"][1]["id"] = json!("p30");
        s["fields"][1]["hint"] = json!("устаревший кэш");
        s["fields"][1]["hint_by"] = json!({"depends_on": "p30", "map": {"зимний": "Зима"}});
        s["fields"][2]["id"] = json!("p56");
        s["fields"][2]["hint"] = json!("Ссылка на методику");
        s["fields"][3]["hint"] = json!("http://private.local/");
    })
    .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let fields = r.body["schema"]["fields"].as_array().unwrap();
    assert_eq!(by_id(fields, "p22")["hint"], "");
    assert_eq!(by_id(fields, "p30")["hint_by"]["map"]["зимний"], "Зима");
    assert_eq!(by_id(fields, "p56")["hint"], "");
    assert_eq!(fields[3]["hint"], "");
}

#[tokio::test]
async fn form_schema_with_wrong_schema_version_is_500() {
    let r = with_schema(|s| s["schema_version"] = json!(1)).await;
    assert_internal(&r);
}

/// Snapshots (which carry the `__export_*` service tables) are for `calc`
/// only: no gateway route may fetch one.
#[tokio::test]
async fn gateway_routes_never_fetch_snapshots() {
    let h = Harness::new().await;
    let id = support::USER;
    let calls = [
        ("GET", URL.to_owned(), None),
        ("GET", "/api/v1/catalog/versions".to_owned(), None),
        ("POST", "/api/v1/calc".to_owned(), Some(r#"{"params":{}}"#)),
        (
            "POST",
            "/api/v1/calc".to_owned(),
            Some(r#"{"params":{"zzz":"1"}}"#),
        ),
        (
            "POST",
            "/api/v1/assessments".to_owned(),
            Some(r#"{"params":{}}"#),
        ),
        ("GET", "/api/v1/assessments".to_owned(), None),
        ("GET", format!("/api/v1/assessments/{id}"), None),
        (
            "PUT",
            format!("/api/v1/assessments/{id}"),
            Some(r#"{"params":{}}"#),
        ),
        (
            "POST",
            format!("/api/v1/assessments/{id}/recalculate"),
            Some("{}"),
        ),
    ];
    for (method, path, body) in calls {
        h.auth(method, &path, body).await;
    }
    assert_eq!(
        h.fakes
            .snapshot_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}
