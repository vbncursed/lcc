//! Binding of form fields to cells.
#![allow(clippy::unwrap_used)]
#![allow(clippy::excessive_nesting)] // why: test code

mod common;

use calc::{
    error::CalcError,
    model::{CalcFailure, CalcModel, FieldValue},
};
use common::{MAIN, mini, mini_tables, params, run};
use serde_json::json;

fn invalid(pairs: &[(&str, serde_json::Value)]) -> (String, String) {
    match mini().calculate(&params(pairs)).unwrap_err() {
        CalcFailure::InvalidParam { field, why } => (field, why),
        other => panic!("{other:?}"),
    }
}

#[test]
fn override_substitutes_alternative_cell_and_effective_follows() {
    let out = run(&mini(), &[("p37", json!("5"))]);
    assert_eq!(out.fields["p37"].effective, Some(FieldValue::one("5")));
    assert_eq!(out.gpat.opex, "5");
    assert_eq!(out.gpat.capex, "35");
}

#[test]
fn input_string_is_coerced_to_number_for_numeric_cell() {
    let out = run(&mini(), &[("p25", json!("7"))]);
    // A1 = 7 * 3, default override = 7 * 2.
    assert_eq!(out.gpat.capex, "35");
    assert_eq!(out.fields["p25"].effective, Some(FieldValue::one("7")));
    let out = run(&mini(), &[("p25", json!("0.035000000000000003"))]);
    assert_eq!(out.fields["p25"].effective, Some(FieldValue::one("0.035")));
    // JSON numbers are accepted defensively.
    let out = run(&mini(), &[("p25", json!(7))]);
    assert_eq!(out.gpat.capex, "35");
}

#[test]
fn non_numeric_text_for_numeric_field_is_invalid_param() {
    for bad in ["abc", "", " ", "NaN", "inf", "1e5", "1,5", "--1", "1.", "."] {
        let (field, _) = invalid(&[("p25", json!(bad))]);
        assert_eq!(field, "p25", "{bad:?}");
    }
}

#[test]
fn reference_field_cannot_be_overridden() {
    let (field, why) = invalid(&[("p17", json!("x"))]);
    assert_eq!(field, "p17");
    assert!(why.contains("read-only"));
}

#[test]
fn unknown_field_is_invalid_param() {
    let (field, why) = invalid(&[("p999", json!("1"))]);
    assert_eq!(field, "p999");
    assert!(why.contains("unknown"));
}

#[test]
fn series_substitutes_ten_cells() {
    let two: Vec<_> = (0..10).map(|_| json!("2")).collect();
    let out = run(&mini(), &[("p50", json!(two))]);
    assert_eq!(out.gpat.lcc, "20");
    assert_eq!(
        out.fields["p50"].effective,
        Some(FieldValue::Many(vec!["2".to_owned(); 10]))
    );
    let out = run(&mini(), &[]);
    assert_eq!(
        out.fields["p50"].effective,
        Some(FieldValue::Many((1..=10).map(|i| i.to_string()).collect()))
    );

    for bad in [json!(["1", "2"]), json!("1"), json!(vec!["x"; 10])] {
        let (field, _) = invalid(&[("p50", bad)]);
        assert_eq!(field, "p50");
    }
}

#[test]
fn fields_report_default_and_effective_for_override() {
    let out = run(&mini(), &[("p37", json!("5"))]);
    let f = &out.fields["p37"];
    assert_eq!(f.default.as_deref(), Some("20"));
    assert_eq!(f.effective, Some(FieldValue::one("5")));
    let f = &out.fields["p25"];
    assert_eq!(f.default, None);
    assert_eq!(f.effective, Some(FieldValue::one("10")));
}

#[test]
fn text_param_for_text_cell_stays_text() {
    let out = run(&mini(), &[("p26", json!("Юг"))]);
    assert_eq!(out.fields["p26"].effective, Some(FieldValue::one("Юг")));
    assert_eq!(out.fields["p17"].effective, Some(FieldValue::one("Юг!")));
}

/// The mini model with the `__binding` row of `id` replaced by `row`.
fn load_with_row(id: &str, row: serde_json::Value) -> Result<CalcModel, CalcError> {
    let mut tables = mini_tables();
    let rows = tables.get_mut("__binding").unwrap();
    rows.retain(|r| r["id"] != id);
    rows.push(row);
    CalcModel::from_tables(&tables)
}

fn assert_malformed(id: &str, row: serde_json::Value) {
    let shown = row.to_string();
    let err = load_with_row(id, row).err().map(|e| e.to_string());
    assert!(
        err.as_deref()
            .is_some_and(|e| e.contains("malformed __binding row")),
        "{shown}: {err:?}"
    );
}

#[test]
fn binding_rows_must_set_and_read_the_right_number_of_cells() {
    let a = |s: &str| json!(s);
    let ten = |col: &str| (0..10).map(|_| json!(col)).collect::<Vec<_>>();
    // Well-formed rows load.
    for (id, row) in [
        (
            "p25",
            json!({"id":"p25","mode":"input","type":"number","set":"C25","effective":"C25"}),
        ),
        (
            "p37",
            json!({"id":"p37","mode":"override","set":"D37","default":"C37","effective":"E37"}),
        ),
        (
            "p17",
            json!({"id":"p17","mode":"reference","effective":"C17"}),
        ),
    ] {
        assert!(load_with_row(id, row).is_ok(), "{id}");
    }
    // Input: exactly one set cell and one effective cell.
    assert_malformed(
        "p25",
        json!({"id":"p25","mode":"input","set":[a("C25"), a("C26")],"effective":"C25"}),
    );
    assert_malformed(
        "p25",
        json!({"id":"p25","mode":"input","set":"C25","effective":[a("C25"), a("C26")]}),
    );
    // Override: one of each, and a default.
    assert_malformed(
        "p37",
        json!({
            "id":"p37",
            "mode":"override",
            "set":[a("D37"), a("D38")],
            "default":"C37",
            "effective":"E37"
        }),
    );
    assert_malformed(
        "p37",
        json!({
            "id":"p37",
            "mode":"override",
            "set":"D37",
            "default":"C37",
            "effective":[a("E37"), a("E38")]
        }),
    );
    assert_malformed(
        "p37",
        json!({"id":"p37","mode":"override","set":"D37","effective":"E37"}),
    );
    // Reference: exactly one effective cell.
    assert_malformed(
        "p17",
        json!({"id":"p17","mode":"reference","effective":[a("C17"), a("C18")]}),
    );
    // Series: ten of each.
    assert_malformed(
        "p50",
        json!({"id":"p50","mode":"series","set":ten("C50"),"effective":"C51"}),
    );
    assert_malformed(
        "p50",
        json!({"id":"p50","mode":"series","set":"C50","effective":ten("C51")}),
    );
}

#[test]
fn binding_row_needs_an_id_and_a_readable_default() {
    assert_malformed(
        "",
        json!({"id":"","mode":"input","set":"C25","effective":"C25"}),
    );
    assert_malformed("", json!({"mode":"input","set":"C25","effective":"C25"}));
    assert_malformed(
        "p37",
        json!({"id":"p37","mode":"override","set":"D37","default":"??","effective":"E37"}),
    );
}

#[test]
fn row_numbers_must_be_whole_and_on_the_sheet() {
    for bad in [json!(1.5), json!(0), json!(1_048_577), json!("7")] {
        let mut tables = mini_tables();
        tables
            .get_mut(MAIN)
            .unwrap()
            .push(json!({"_row": bad, "A": 1}));
        assert!(CalcModel::from_tables(&tables).is_err(), "{bad}");
    }
    let mut tables = mini_tables();
    tables
        .get_mut(MAIN)
        .unwrap()
        .push(json!({"_row": 1_048_576, "A": 1}));
    assert!(CalcModel::from_tables(&tables).is_ok());
}

#[test]
fn tables_with_a_double_underscore_name_are_not_sheets() {
    let mut tables = mini_tables();
    tables.insert("__notes".to_owned(), vec![json!({"text": "anything"})]);
    assert!(CalcModel::from_tables(&tables).is_ok());
}
