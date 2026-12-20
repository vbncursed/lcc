//! Schema v2 rules at the gateway: modes, dependent lists, series.
#![allow(clippy::unwrap_used)]
#![allow(clippy::too_many_arguments)] // why: test code

mod support;

use prost_types::value::Kind;
use serde_json::{Value, json};
use support::{Harness, calc, error_field};

fn received(h: &Harness, key: &str) -> Kind {
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    seen.msg.params.unwrap().fields[key].kind.clone().unwrap()
}

fn s(v: &str) -> Kind {
    Kind::StringValue(v.into())
}

#[tokio::test]
async fn reference_field_is_read_only_400() {
    let h = Harness::new().await;
    // Even the initial value is refused.
    for v in [r#""derived""#, r#""other""#] {
        let r = calc(&h, &format!(r#"{{"ref":{v}}}"#)).await;
        assert_eq!(r.status, 400, "{:?}", r.body);
        assert_eq!(r.body["code"], "read_only");
        assert_eq!(error_field(&r), "ref");
    }
    assert!(h.fakes.calc.lock().unwrap().is_none());
}

#[tokio::test]
async fn override_field_accepts_alternative_value() {
    let h = Harness::new().await;
    let r = calc(&h, r#"{"ovr":7.50}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(received(&h, "ovr"), s("7.5"));
    let r = calc(&h, r#"{"ovr":"abc"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("ovr")));
}

#[tokio::test]
async fn override_absent_key_is_accepted() {
    let h = Harness::new().await;
    let r = calc(&h, r#"{"n1":1}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let seen = h.fakes.calc.lock().unwrap().clone().unwrap();
    assert!(!seen.msg.params.unwrap().fields.contains_key("ovr"));
}

#[tokio::test]
async fn dependent_select_validates_against_parent_value() {
    let h = Harness::new().await;
    let r = calc(&h, r#"{"p22":"Нефть / Газ","p25":"40","p26":"50"}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(received(&h, "p26"), s("50"));
    // 250 is not allowed for pressure 40.
    let r = calc(&h, r#"{"p25":"40","p26":"250"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("p26")));
    // 25 belongs to pressure 16, not 40.
    let r = calc(&h, r#"{"p25":"40","p26":"25"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("p26")));
    let r = calc(&h, r#"{"p25":"16","p26":"25"}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    // Numbers are compared by their text.
    let r = calc(&h, r#"{"p25":16,"p26":25}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    // The parent's own list is checked against its parent.
    let r = calc(&h, r#"{"p22":"Вода","p25":"40"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("p25")));
}

#[tokio::test]
async fn dependent_select_uses_initial_of_parent_when_absent() {
    let h = Harness::new().await;
    // p25 absent => initial "40"; p26 "80" valid for 40, "25" is not.
    let r = calc(&h, r#"{"p26":"80"}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let r = calc(&h, r#"{"p26":"25"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("p26")));
    // p22 absent => initial "Нефть / Газ"; 10 is only for "Вода".
    let r = calc(&h, r#"{"p25":"10"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("p25")));
}

#[tokio::test]
async fn invalid_parent_value_is_reported_on_the_parent_itself() {
    let h = Harness::new().await;
    // 99 is not an option of p25, whatever p26 says.
    let r = calc(&h, r#"{"p25":"99","p26":"50"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("p25")));
    assert_eq!(r.body["code"], "invalid_argument");
    assert!(
        r.body["message"]
            .as_str()
            .unwrap()
            .contains("allowed options"),
        "{:?}",
        r.body
    );
}

#[tokio::test]
async fn unknown_parent_value_is_400_on_parent() {
    let h = Harness::new().await;
    // "y" is a valid q1 option but not a key of q2's map.
    let r = calc(&h, r#"{"q1":"y","q2":"1"}"#).await;
    assert_eq!(
        (r.status, error_field(&r)),
        (400, &json!("q1")),
        "{:?}",
        r.body
    );
    let msg = r.body["message"].as_str().unwrap();
    assert!(msg.contains("does not allow"), "{msg}");
    assert!(!msg.contains("allowed options"), "{msg}");
    // The same holds when the parent is absent and its initial is the culprit
    // only if the dependent is present; an absent dependent is never blamed.
    let r = calc(&h, r#"{"q1":"y"}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let r = calc(&h, r#"{"q1":"x","q2":"1"}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
}

const ONE_TENTH: &str = r"[0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1]";

const AUTO_SIX: &str = r"[0.166666666666667,0.166666666666667,0.166666666666667,0.166666666666667,0.166666666666667,0.166666666666667,0,0,0,0]";
const AUTO_SEVEN: &str = r"[0.142857142857143,0.142857142857143,0.142857142857143,0.142857142857143,0.142857142857143,0.142857142857143,0.142857142857143,0,0,0]";

async fn with_construction_series() -> Harness {
    let h = Harness::new().await;
    let mut schema = support::form_schema();
    let Some(Kind::ListValue(list)) = schema.fields.get_mut("fields").unwrap().kind.as_mut() else {
        panic!()
    };
    let mut fields: Vec<Value> = list.values.iter().map(pvalue_json).collect();
    let template = find(&mut fields, "ser").clone();
    for id in ["p109", "p122"] {
        let mut field = template.clone();
        field["id"] = json!(id);
        fields.push(field);
    }
    let Value::Object(map) = json!({"schema_version": 2, "fields": fields}) else {
        panic!()
    };
    *h.fakes.schema.lock().unwrap() = Some(prost_struct(&map));
    h
}

#[tokio::test]
async fn equal_construction_shares_with_excel_rounding_pass_calc_export_and_update() {
    let h = with_construction_series().await;
    for (id, shares) in [
        ("p109", AUTO_SIX),
        ("p109", AUTO_SEVEN),
        ("p122", AUTO_SIX),
        ("p122", AUTO_SEVEN),
    ] {
        let params = format!(r#"{{"{id}":{shares}}}"#);
        let r = calc(&h, &params).await;
        assert_eq!(r.status, 200, "calc {id}: {:?}", r.body);
        let Kind::ListValue(l) = received(&h, id) else {
            panic!()
        };
        assert_eq!(l.values.len(), 10);
        let body = format!(r#"{{"params":{params}}}"#);
        let r = h.auth("POST", "/api/v1/export", Some(&body)).await;
        assert_eq!(r.status, 200, "export {id}: {:?}", r.body);
        let body = format!(r#"{{"title":"t","params":{params},"status":"draft"}}"#);
        let path = format!("/api/v1/assessments/{}", support::USER);
        let r = h.auth("PUT", &path, Some(&body)).await;
        assert_eq!(r.status, 200, "update {id}: {:?}", r.body);
    }
}

#[tokio::test]
async fn construction_rounding_exception_never_accepts_other_overfull_series() {
    let h = with_construction_series().await;
    for id in ["p109", "p122", "ser"] {
        let uneven = r"[1,0.000000000000001,0,0,0,0,0,0,0,0]";
        let excessive = r"[0.166666666666668,0.166666666666668,0.166666666666668,0.166666666666668,0.166666666666668,0.166666666666668,0,0,0,0]";
        for shares in [uneven, excessive] {
            let r = calc(&h, &format!(r#"{{"{id}":{shares}}}"#)).await;
            assert_eq!((r.status, error_field(&r)), (400, &json!(id)), "{shares}");
        }
    }
    let r = calc(&h, &format!(r#"{{"ser":{AUTO_SEVEN}}}"#)).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("ser")));
}

#[tokio::test]
async fn series_accepts_ten_shares_summing_to_one() {
    let h = Harness::new().await;
    let r = calc(&h, &format!(r#"{{"ser":{ONE_TENTH}}}"#)).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let Kind::ListValue(l) = received(&h, "ser") else {
        panic!("not a list")
    };
    assert_eq!(l.values.len(), 10);
    assert!(l.values.iter().all(|v| v.kind == Some(s("0.1"))));
    let r = calc(&h, r#"{"ser":["0","0","0","0","0","0","0","0","0","0.5"]}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
}

#[tokio::test]
async fn series_rejects_sum_over_one() {
    let h = Harness::new().await;
    // 0.1 * 9 + 0.1000000000000000000000000001 > 1 only in exact arithmetic.
    let r = calc(
        &h,
        r#"{"ser":[0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1,0.1000000000000000000000000001]}"#,
    )
    .await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("ser")));
    let r = calc(&h, r#"{"ser":[1,1,0,0,0,0,0,0,0,0]}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("ser")));
    assert!(h.fakes.calc.lock().unwrap().is_none());
}

#[tokio::test]
async fn series_rejects_wrong_length_and_negative_share() {
    let h = Harness::new().await;
    for bad in [
        "[]",
        "[0.1,0.1]",
        "[0,0,0,0,0,0,0,0,0,0,0]",
        r#""0.1""#,
        "0.1",
        r#"[0,0,0,0,0,0,0,0,0,"x"]"#,
        "[0,0,0,0,0,0,0,0,0,1e-1]",
        "[0,0,0,0,0,0,0,0,0,null]",
        "[0.5,0,0,0,0,0,0,0,0,-0.1]",
        r#"[0.5,0,0,0,0,0,0,0,0,"-0.1"]"#,
    ] {
        let r = calc(&h, &format!(r#"{{"ser":{bad}}}"#)).await;
        assert_eq!((r.status, error_field(&r)), (400, &json!("ser")), "{bad}");
    }
    assert!(h.fakes.calc.lock().unwrap().is_none());
}

#[tokio::test]
async fn series_shares_keep_exact_decimals() {
    let h = Harness::new().await;
    let r = calc(
        &h,
        r#"{"ser":[0.10,"0.250",0,0,0,0,0,0,0,0.1234567890123456789]}"#,
    )
    .await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    let Kind::ListValue(l) = received(&h, "ser") else {
        panic!("not a list")
    };
    let got: Vec<_> = l.values.iter().map(|v| v.kind.clone().unwrap()).collect();
    assert_eq!(got[0], s("0.1"));
    assert_eq!(got[1], s("0.25"));
    assert_eq!(got[2], s("0"));
    assert_eq!(got[9], s("0.1234567890123456789"));
}

#[tokio::test]
async fn schema_without_version_2_is_rejected_with_500() {
    for schema in [
        json!({"fields": []}),
        json!({"schema_version": 1, "fields": []}),
        json!({"schema_version": 3, "fields": []}),
    ] {
        let h = Harness::new().await;
        let Value::Object(map) = schema else { panic!() };
        *h.fakes.schema.lock().unwrap() = Some(prost_struct(&map));
        assert_internal_error_without_calc(&h).await;
    }
}

/// `/calc` fails with an opaque 500 and never reaches the calc service.
async fn assert_internal_error_without_calc(h: &Harness) {
    let r = calc(h, "{}").await;
    assert_eq!(r.status, 500, "{:?}", r.body);
    assert_eq!(r.body["code"], "internal");
    assert_eq!(r.body["message"], "internal error");
    assert!(h.fakes.calc.lock().unwrap().is_none());
}

fn prost_struct(map: &serde_json::Map<String, Value>) -> prost_types::Struct {
    prost_types::Struct {
        fields: map
            .iter()
            .map(|(k, v)| (k.clone(), prost_value(v)))
            .collect(),
    }
}

fn prost_value(v: &Value) -> prost_types::Value {
    let kind = match v {
        Value::Null => Kind::NullValue(0),
        Value::Bool(b) => Kind::BoolValue(*b),
        Value::Number(n) => Kind::NumberValue(n.as_f64().unwrap()),
        Value::String(s) => Kind::StringValue(s.clone()),
        Value::Array(a) => Kind::ListValue(prost_types::ListValue {
            values: a.iter().map(prost_value).collect(),
        }),
        Value::Object(o) => Kind::StructValue(prost_struct(o)),
    };
    prost_types::Value { kind: Some(kind) }
}

async fn malformed_schema_is_500(patch: impl FnOnce(&mut Vec<Value>)) {
    let h = Harness::new().await;
    let mut schema = support::form_schema();
    let Some(Kind::ListValue(l)) = schema.fields.get_mut("fields").unwrap().kind.as_mut() else {
        panic!()
    };
    let mut fields: Vec<Value> = l.values.iter().map(pvalue_json).collect();
    patch(&mut fields);
    let schema = json!({"schema_version": 2, "fields": fields});
    let Value::Object(map) = schema else { panic!() };
    *h.fakes.schema.lock().unwrap() = Some(prost_struct(&map));
    assert_internal_error_without_calc(&h).await;
}

fn pvalue_json(v: &prost_types::Value) -> Value {
    match v.kind.as_ref().unwrap() {
        Kind::NullValue(_) => Value::Null,
        Kind::BoolValue(b) => json!(b),
        Kind::NumberValue(n) => json!(n),
        Kind::StringValue(s) => json!(s),
        Kind::ListValue(l) => Value::Array(l.values.iter().map(pvalue_json).collect()),
        Kind::StructValue(st) => Value::Object(
            st.fields
                .iter()
                .map(|(k, v)| (k.clone(), pvalue_json(v)))
                .collect(),
        ),
    }
}

fn find<'a>(fields: &'a mut [Value], id: &str) -> &'a mut Value {
    fields.iter_mut().find(|f| f["id"] == id).unwrap()
}

#[tokio::test]
async fn schema_with_unknown_kind_is_rejected_with_500() {
    malformed_schema_is_500(|f| find(f, "n1")["kind"] = json!("date")).await;
}

#[tokio::test]
async fn schema_with_missing_kind_is_rejected_with_500() {
    malformed_schema_is_500(|f| {
        find(f, "n1").as_object_mut().unwrap().remove("kind");
    })
    .await;
}

#[tokio::test]
async fn schema_with_duplicate_field_ids_is_rejected_with_500() {
    // A later field must not replace the reference field `ref`.
    malformed_schema_is_500(|f| {
        let mut dup = find(f, "ref").clone();
        dup["mode"] = json!("input");
        f.push(dup);
    })
    .await;
}

#[tokio::test]
async fn schema_with_non_string_option_is_rejected_with_500() {
    malformed_schema_is_500(|f| find(f, "sel")["options"] = json!(["a", 1])).await;
}

#[tokio::test]
async fn schema_with_non_string_option_in_map_is_rejected_with_500() {
    malformed_schema_is_500(|f| {
        find(f, "p25")["options_by"]["map"]["Вода"] = json!([10]);
    })
    .await;
}

#[tokio::test]
async fn schema_with_unknown_mode_is_rejected_with_500() {
    malformed_schema_is_500(|f| find(f, "n1")["mode"] = json!("magic")).await;
}

#[tokio::test]
async fn schema_with_unknown_parent_is_rejected_with_500() {
    malformed_schema_is_500(|f| find(f, "p25")["options_by"]["depends_on"] = json!("nope")).await;
}

#[tokio::test]
async fn schema_with_bad_options_by_is_rejected_with_500() {
    malformed_schema_is_500(|f| find(f, "p25")["options_by"] = json!("oops")).await;
}

#[tokio::test]
async fn unknown_key_is_still_400() {
    let h = Harness::new().await;
    let r = calc(&h, r#"{"zzz":"1"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("zzz")));
    assert_eq!(r.body["code"], "invalid_argument");
    let r = h
        .auth("POST", "/api/v1/calc", Some(r#"{"params":[]}"#))
        .await;
    assert_eq!(r.status, 400);
}

#[tokio::test]
async fn numbers_are_still_normalised_to_decimal_strings() {
    let h = Harness::new().await;
    let r = calc(&h, r#"{"n1":12.50,"sel":"a","free":5,"txt":"x"}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    assert_eq!(received(&h, "n1"), s("12.5"));
    assert_eq!(received(&h, "free"), s("5"));
    let r = calc(&h, r#"{"n1":1e3}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("n1")));
}

#[tokio::test]
async fn legacy_decommission_year_is_an_integer_between_one_and_thirty_five() {
    let h = Harness::new().await;
    let mut schema = support::form_schema();
    let Some(Kind::ListValue(list)) = schema.fields.get_mut("fields").unwrap().kind.as_mut() else {
        panic!()
    };
    let mut fields: Vec<Value> = list.values.iter().map(pvalue_json).collect();
    let mut year = find(&mut fields, "n1").clone();
    year["id"] = json!("p113");
    fields.push(year);
    let Value::Object(map) = json!({"schema_version": 2, "fields": fields}) else {
        panic!()
    };
    *h.fakes.schema.lock().unwrap() = Some(prost_struct(&map));
    for valid in ["1", "35", "1.0"] {
        let r = calc(&h, &format!(r#"{{"p113":{valid}}}"#)).await;
        assert_eq!(r.status, 200, "{valid}: {:?}", r.body);
    }
    for invalid in ["0", "36", "1.5", "-1"] {
        let r = calc(&h, &format!(r#"{{"p113":{invalid}}}"#)).await;
        assert_eq!(
            (r.status, error_field(&r)),
            (400, &json!("p113")),
            "{invalid}"
        );
    }
}

#[tokio::test]
async fn dependent_select_requires_parent_without_initial() {
    let h = Harness::new().await;
    // d1 is derived: no initial, so d2 cannot be checked without it.
    let r = calc(&h, r#"{"d2":"1"}"#).await;
    assert_eq!(r.status, 400, "{:?}", r.body);
    assert_eq!(error_field(&r), "d1");
    assert_eq!(r.body["message"], "required to validate d2");
    assert!(h.fakes.calc.lock().unwrap().is_none());
    let r = calc(&h, r#"{"d1":"x","d2":"1"}"#).await;
    assert_eq!(r.status, 200, "{:?}", r.body);
    // A parent value that allows no choice is still rejected on the parent.
    let r = calc(&h, r#"{"d1":"y","d2":"1"}"#).await;
    assert_eq!((r.status, error_field(&r)), (400, &json!("d1")));
}
