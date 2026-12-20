//! Mini model: loading, results and number formatting.
#![allow(clippy::unwrap_used, clippy::excessive_precision)]
#![allow(clippy::excessive_nesting)] // why: test code

mod common;

use calc::{
    format::number_to_decimal_string,
    model::{CalcFailure, CalcModel, FieldValue, Variant},
};
use common::{
    MAIN, export_tables_rows, f, mini, mini_tables, mini_tables_with, run, sheet, snapshot_of,
};
use proto::catalog::v1::Snapshot;
use serde_json::json;
use tonic::{Code, Status};

#[test]
fn snapshot_without_binding_is_failed_precondition() {
    let err = CalcModel::from_snapshot(&Snapshot::default())
        .err()
        .unwrap();
    assert_eq!(Status::from(err).code(), Code::FailedPrecondition);

    let mut tables = mini_tables();
    tables.remove("__binding");
    let err = CalcModel::from_snapshot(&snapshot_of(&tables))
        .err()
        .unwrap();
    assert_eq!(Status::from(err).code(), Code::FailedPrecondition);

    let mut tables = mini_tables();
    tables.remove(MAIN);
    assert!(CalcModel::from_tables(&tables).is_err());
}

#[test]
fn mini_model_calculates_results_from_binding() {
    let out = run(&mini(), &[]);
    assert_eq!(out.gpat.capex, "50");
    assert_eq!(out.gpat.capex_smr, "25");
    assert_eq!(out.gpat.capex_mtr, "12.5");
    assert_eq!(out.gpat.opex, "20");
    assert_eq!(out.gpat.other_expenses, "7");
    assert_eq!(out.gpat.lcc, "55");
    assert_eq!(out.gpat.lcc_d, "12");
    assert_eq!(out.steel.capex, "100");
    assert_eq!(out.steel.capex_smr, "50");
    assert_eq!(out.steel.capex_mtr, "25");
    assert_eq!(out.steel.opex, "21");
    assert_eq!(out.steel.lcc, "0.75");
    assert_eq!(out.steel.lcc_d, "112");
}

#[test]
fn empty_params_keep_workbook_state() {
    let out = run(&mini(), &[]);
    assert_eq!(out.fields["p25"].effective, Some(FieldValue::one("10")));
    assert_eq!(out.fields["p26"].effective, Some(FieldValue::one("Север")));
    assert_eq!(out.fields["p17"].effective, Some(FieldValue::one("Север!")));
    assert_eq!(out.fields["p37"].effective, Some(FieldValue::one("20")));
    assert_eq!(out.fields.len(), 5);
}

#[test]
fn error_in_result_cell_is_failed_precondition() {
    let model = CalcModel::from_tables(&mini_tables_with("1/0")).unwrap();
    let err = model.calculate(&serde_json::Map::new()).unwrap_err();
    match &err {
        CalcFailure::ModelError { cell, error, .. } => {
            assert!(cell.ends_with("H5"), "{cell}");
            assert_eq!(error, "#DIV/0!");
        }
        other => panic!("{other:?}"),
    }
    let status = Status::from(err);
    assert_eq!(status.code(), Code::FailedPrecondition);
    assert!(!status.message().contains("H5"), "details stay in the log");
}

#[test]
fn bad_rows_are_catalog_gaps_not_panics() {
    let mut tables = mini_tables();
    tables
        .get_mut(MAIN)
        .unwrap()
        .push(json!({"_row": 99, "A": {"f": "SUM((", "v": null}}));
    let err = CalcModel::from_tables(&tables).err().unwrap();
    assert_eq!(Status::from(err).code(), Code::FailedPrecondition);

    let mut tables = mini_tables();
    tables.get_mut(MAIN).unwrap().push(json!({"A": 1}));
    assert!(CalcModel::from_tables(&tables).is_err());
}

#[test]
fn from_snapshot_and_from_tables_agree() {
    let tables = mini_tables();
    let a = CalcModel::from_tables(&tables).unwrap();
    let b = CalcModel::from_snapshot(&snapshot_of(&tables)).unwrap();
    let pairs = [("p25", json!("3.5")), ("p37", json!("1.25"))];
    let (x, y) = (run(&a, &pairs), run(&b, &pairs));
    assert_eq!(x, y);
    assert_eq!(run(&a, &[]), run(&b, &[]));
}

#[test]
fn number_formatting_is_shortest_exact() {
    let table: [(f64, &str); 12] = [
        (139_266.747_729_262_19, "139266.7477292622"),
        (0.035_000_000_000_000_003, "0.035"),
        (1e21, "1000000000000000000000"),
        (5e-7, "0.0000005"),
        (-0.0, "0"),
        (0.0, "0"),
        (0.1 + 0.2, "0.30000000000000004"),
        (42.0, "42"),
        (-1.5, "-1.5"),
        (1e-10, "0.0000000001"),
        (123_456_789_012_345_680.0, "123456789012345680"),
        (-2e-7, "-0.0000002"),
    ];
    for (x, want) in table {
        assert_eq!(number_to_decimal_string(x), want);
        // Always exact: the text parses back to the same double.
        assert_eq!(
            want.parse::<f64>().unwrap().to_bits(),
            if x == 0.0 {
                0.0f64.to_bits()
            } else {
                x.to_bits()
            }
        );
    }
    // Excel prints 17 digits (`0.035000000000000003`); the shortest text of
    // the same double is `0.035`, so oracle comparisons must be numeric.
    let excel: f64 = "51653.705904963339".parse().unwrap();
    assert_eq!(
        number_to_decimal_string(excel).parse::<f64>().unwrap(),
        excel
    );
}

#[test]
fn model_includes_instruction_and_passport_sheets() {
    let mut tables = mini_tables();
    tables.insert(
        "1. Паспорт".to_owned(),
        sheet(&[("B3", f("'2. Модель'!C25*2")), ("B4", json!("Север"))]),
    );
    tables.insert(
        "0. Инструкция".to_owned(),
        sheet(&[
            ("B1", f("'1. Паспорт'!B3+1")),
            ("A1", f("'1. Паспорт'!B4&\"!\"")),
        ]),
    );
    let model = CalcModel::from_tables(&tables).unwrap();
    let xl = model.xl_model();
    let mut ev = xl.evaluator(xlcalc::Overrides::new());
    let (instruction, passport) = (
        xl.sheet_id("0. Инструкция").unwrap(),
        xl.sheet_id("1. Паспорт").unwrap(),
    );
    assert_eq!(ev.value(passport, 2, 3), xlcalc::Value::Number(20.0));
    assert_eq!(ev.value(instruction, 2, 1), xlcalc::Value::Number(21.0));
    assert_eq!(
        ev.value(instruction, 1, 1),
        xlcalc::Value::Text("Север!".to_owned())
    );
    // The form still works with the extra sheets around.
    assert_eq!(run(&model, &[]), run(&mini(), &[]));
}

#[test]
fn snapshot_without_export_tables_has_no_template() {
    let tables = mini_tables();
    assert!(
        CalcModel::from_tables(&tables)
            .unwrap()
            .export_template()
            .is_none()
    );
    let model = CalcModel::from_snapshot(&snapshot_of(&tables)).unwrap();
    assert!(model.export_template().is_none());
}

#[test]
fn malformed_export_tables_are_rejected_with_generic_message() {
    let cells_only = |tables: &mut std::collections::BTreeMap<_, _>| {
        tables.insert("__export_cells".to_owned(), vec![]);
    };
    let mut tables = mini_tables();
    cells_only(&mut tables); // the template table is missing
    let mut broken_b64 = mini_tables();
    broken_b64.insert(
        "__export_template".to_owned(),
        vec![json!({"path": "secret/path.xml", "b64": "***"})],
    );
    cells_only(&mut broken_b64);
    let mut no_rules = mini_tables();
    no_rules.insert("__export_template".to_owned(), vec![]);
    cells_only(&mut no_rules);
    // A gap in the part numbers.
    let (mut parts, cells) = export_tables_rows();
    let valid = (parts.clone(), cells.clone());
    parts.retain(|r| r["part"] != 1);
    let mut gap = mini_tables();
    gap.insert("__export_template".to_owned(), parts);
    gap.insert("__export_cells".to_owned(), cells);
    // The template table without the cells table.
    let mut no_cells = mini_tables();
    no_cells.insert("__export_template".to_owned(), valid.0.clone());
    // The same rows intact are fine.
    let mut fine = mini_tables();
    fine.insert("__export_template".to_owned(), valid.0);
    fine.insert("__export_cells".to_owned(), valid.1);
    let model = CalcModel::from_snapshot(&snapshot_of(&fine)).unwrap();
    assert_eq!(
        model.export_template().unwrap().parts["xl/big.bin"].len(),
        524_288 * 2 + 5
    );

    for tables in [tables, broken_b64, no_rules, gap, no_cells] {
        for err in [
            CalcModel::from_tables(&tables).err().unwrap(),
            CalcModel::from_snapshot(&snapshot_of(&tables))
                .err()
                .unwrap(),
        ] {
            let status = Status::from(err);
            assert_eq!(status.code(), Code::FailedPrecondition);
            assert_eq!(status.message(), "the catalog does not cover this request");
        }
    }
}

#[test]
fn variant_figures_pair_each_result_key_with_its_field() {
    let v = Variant {
        capex: "1".into(),
        capex_smr: "2".into(),
        capex_mtr: "3".into(),
        opex: "4".into(),
        other_expenses: "5".into(),
        other_income: "6".into(),
        taxes: "7".into(),
        profit_payments: "8".into(),
        lcc: "9".into(),
        lcc_d: "10".into(),
    };
    let keys: Vec<_> = v.figures().iter().map(|(k, _)| *k).collect();
    assert_eq!(
        keys,
        [
            "capex",
            "capex_smr",
            "capex_mtr",
            "opex",
            "other_expenses",
            "other_income",
            "taxes",
            "profit_payments",
            "lcc",
            "lcc_d"
        ]
    );
    let values: Vec<_> = v.figures().iter().map(|(_, x)| *x).collect();
    assert_eq!(values, ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]);
}
