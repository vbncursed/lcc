//! `OpenAPI` document: snapshot and route coverage.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting, clippy::too_many_arguments)] // why: test code

mod support;

use std::collections::BTreeSet;

use serde_json::Value;
use support::{Harness, USER};

const EXCLUDED: [&str; 4] = ["/docs", "/openapi.json", "/health", "/ready"];

#[tokio::test]
async fn openapi_matches_snapshot() {
    let h = Harness::new().await;
    let spec = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let actual = serde_json::to_string_pretty(&spec).unwrap() + "\n";
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/snapshots/openapi.json");
    if std::env::var_os("UPDATE_SNAPSHOT").is_some() {
        std::fs::write(path, &actual).unwrap();
    }
    let expected =
        std::fs::read_to_string(path).expect("snapshot missing: run with UPDATE_SNAPSHOT=1");
    assert_eq!(
        actual, expected,
        "OpenAPI changed; regenerate with UPDATE_SNAPSHOT=1"
    );
}

/// Paths the router serves, read from its debug representation.
fn served_paths(router: &axum::Router) -> BTreeSet<String> {
    let dbg = format!("{router:?}");
    let mut out = BTreeSet::new();
    for part in dbg.split('"').skip(1).step_by(2) {
        if part.starts_with('/') {
            out.insert(part.to_owned());
        }
    }
    out
}

#[tokio::test]
async fn every_route_is_in_openapi() {
    let h = Harness::new().await;
    let spec: Value = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let in_spec: BTreeSet<(String, String)> = spec["paths"]
        .as_object()
        .unwrap()
        .iter()
        .flat_map(|(p, item)| {
            item.as_object()
                .unwrap()
                .keys()
                .map(|m| (p.clone(), m.to_uppercase()))
                .collect::<Vec<_>>()
        })
        .collect();

    let paths = served_paths(&h.app);
    assert!(
        paths.contains("/api/v1/calc"),
        "debug parsing broke: {paths:?}"
    );
    let mut served = BTreeSet::new();
    for path in paths.iter().filter(|p| !EXCLUDED.contains(&p.as_str())) {
        for method in ["GET", "POST", "PUT", "DELETE", "PATCH"] {
            let concrete = path.replace("{id}", USER);
            let r = h.send(method, &concrete, None, &[], Some("{}")).await;
            if r.status != 405 && r.status != 404 {
                served.insert((path.clone(), method.to_owned()));
            }
        }
    }
    assert_eq!(served, in_spec);
}

#[tokio::test]
async fn openapi_documents_version_as_optional_query_param() {
    let h = Harness::new().await;
    let spec = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let params = &spec["paths"]["/api/v1/catalog/form-schema"]["get"]["parameters"];
    let p = &params[0];
    assert_eq!(p["name"], "version");
    assert_eq!(p["in"], "query");
    assert_ne!(p["required"], true);
    assert!(spec["components"]["schemas"]["ApiError"].is_object());
    assert!(spec["components"]["schemas"]["ErrorBody"].is_null());
}

#[tokio::test]
async fn openapi_documents_form_field_schema() {
    let h = Harness::new().await;
    let spec = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let schemas = &spec["components"]["schemas"];
    for name in [
        "FormSchemaBody",
        "FormFieldDto",
        "OptionsBy",
        "FormSchemaDto",
    ] {
        assert!(schemas[name].is_object(), "missing schema {name}");
    }
    let values = |name: &str| -> BTreeSet<String> {
        schemas[name]["enum"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} has no enum"))
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect()
    };
    let set = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<_>>();
    assert_eq!(
        values("FieldMode"),
        set(&["input", "reference", "override", "series"])
    );
    assert_eq!(values("FieldKind"), set(&["select", "number", "text"]));

    let initial_prop = &schemas["FormFieldDto"]["properties"]["initial"];
    let one_of = initial_prop["oneOf"].as_array().unwrap();
    assert_eq!(one_of[0]["$ref"], "#/components/schemas/Initial");
    assert_eq!(one_of[1]["type"], "null", "initial must be nullable");
    let required: Vec<&str> = schemas["FormFieldDto"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(required.contains(&"derived"), "{required:?}");
    assert!(!required.contains(&"initial"), "{required:?}");
    let initial = &schemas["Initial"];
    let text = initial.to_string();
    assert!(
        initial["oneOf"].as_array().is_some_and(|a| a.len() == 2),
        "{text}"
    );
    assert!(
        text.contains("\"string\"") && text.contains("\"array\""),
        "{text}"
    );

    let op = &spec["paths"]["/api/v1/catalog/form-schema"]["get"]["responses"];
    assert!(
        op["200"]["content"]["application/json"]["schema"]["$ref"]
            .as_str()
            .is_some_and(|r| r.ends_with("/FormSchemaDto"))
    );
    assert!(op["500"].is_object(), "500 not documented");
}

#[tokio::test]
async fn openapi_documents_calc_fields() {
    let h = Harness::new().await;
    let spec = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let schemas = &spec["components"]["schemas"];
    for name in ["CalcResultDto", "FieldStateDto", "FieldValue"] {
        assert!(schemas[name].is_object(), "missing schema {name}");
    }
    assert_eq!(
        schemas["CalcResultDto"]["properties"]["fields"]["additionalProperties"]["$ref"],
        "#/components/schemas/FieldStateDto"
    );
    let required: Vec<&str> = schemas["CalcResultDto"]["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(required.contains(&"fields"), "{required:?}");
    let value = schemas["FieldValue"].to_string();
    assert!(
        schemas["FieldValue"]["oneOf"]
            .as_array()
            .is_some_and(|a| a.len() == 2),
        "{value}"
    );
    assert!(
        value.contains("\"string\"") && value.contains("\"array\""),
        "{value}"
    );
}

/// Client generators name functions after `operationId`; a repeat silently drops one operation.
#[tokio::test]
async fn operation_ids_are_unique() {
    let h = Harness::new().await;
    let spec = h.send("GET", "/openapi.json", None, &[], None).await.body;
    let mut seen = BTreeSet::new();
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            let id = op["operationId"].as_str().unwrap_or_default();
            assert!(!id.is_empty(), "{method} {path} has no operationId");
            assert!(
                seen.insert(id.to_owned()),
                "duplicate operationId {id} ({method} {path})"
            );
        }
    }
}
