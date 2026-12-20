#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::unreadable_literal,
    clippy::assert_is_empty
)]

mod common;
use std::time::Instant;

use common::*;
use xlcalc::{Diagnostic, ExcelError, ModelBuilder, ModelError, Overrides, Value};

fn close(v: &Value, want: f64) {
    match v {
        Value::Number(n) => assert!((n - want).abs() < 1e-30, "{n:e} vs {want:e}"),
        other => panic!("not a number: {other:?}"),
    }
}

#[test]
fn float_equality_compares_at_15_significant_digits() {
    assert_eq!(eval("0.1+0.2=0.3"), Value::Bool(true));
    assert_eq!(eval("IF(0.1+0.2=0.3,1,0)"), num(1.0));
    assert_eq!(eval("1/3*3=1"), Value::Bool(true));
    assert_eq!(eval("0.1+0.2>0.3"), Value::Bool(false));
    assert_eq!(eval("0.1+0.2>=0.3"), Value::Bool(true));
    assert_eq!(eval("0.1+0.2<=0.3"), Value::Bool(true));
    assert_eq!(eval("0.1+0.2<0.3"), Value::Bool(false));
    assert_eq!(eval("0.1+0.2<>0.3"), Value::Bool(false));
    // genuinely different numbers still differ
    assert_eq!(eval("1.000000000001=1"), Value::Bool(false));
    assert_eq!(eval("1.000000000001>1"), Value::Bool(true));
    assert_eq!(eval("0=1E-20"), Value::Bool(false));
    assert_eq!(eval("-0.1-0.2=-0.3"), Value::Bool(true));
}

#[test]
fn final_subtraction_snaps_tiny_results_to_zero() {
    assert_eq!(eval("0.5-0.4-0.1"), num(0.0));
    assert_eq!(eval("0.1+0.2-0.3"), num(0.0));
    assert_eq!(eval("0.3-0.1-0.2"), num(0.0));
    assert_eq!(eval("0.1+-0.1"), num(0.0));
    let cells = [("A1", "0.5"), ("A2", "0.4"), ("A3", "0.1")];
    assert_eq!(eval_in(&cells, "A1-A2-A3"), num(0.0));
}

#[test]
fn nested_subtraction_does_not_snap() {
    close(&eval("1*(0.5-0.4-0.1)"), -2.7755575615628914e-17);
    close(&eval("(0.5-0.4-0.1)*1"), -2.7755575615628914e-17);
    close(&eval("ABS(0.5-0.4-0.1)"), 2.7755575615628914e-17);
    close(&eval("SUM(0.5-0.4-0.1)"), -2.7755575615628914e-17);
}

#[test]
fn snap_does_not_touch_genuine_small_differences() {
    assert_eq!(eval("1E-20-0"), num(1e-20));
    assert_eq!(eval("1.0000001-1"), num(1.0000001 - 1.0));
    assert_eq!(eval("1E-20+1E-20"), num(2e-20));
    assert_eq!(eval("3-1"), num(2.0));
    assert_eq!(eval("1+1E-14"), num(1.0 + 1e-14));
    assert_eq!(eval("1E-14-0"), num(1e-14));
}

#[test]
fn if_with_one_argument_is_rejected() {
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("S");
    assert!(b.set_formula(s, 1, 1, "IF(TRUE)", None).is_err());
    assert!(b.set_formula(s, 1, 1, "IF(TRUE,1)", None).is_ok());
}

fn big_table() -> xlcalc::Model {
    let mut b = ModelBuilder::new();
    let t = b.add_sheet("T");
    for r in 1..=60_000u32 {
        for c in 1..=15u32 {
            b.set_constant(t, c, r, Value::Number(f64::from(r + c)));
        }
    }
    let m = b.add_sheet("M");
    for i in 1..=200u32 {
        b.set_formula(m, 1, i, &format!("VLOOKUP({i},T!A1:O60000,2,0)"), None)
            .unwrap();
    }
    b.build().unwrap()
}

#[test]
fn range_over_constant_table_is_not_scanned_cellwise() {
    let model = big_table();
    let m = model.sheet_id("M").unwrap();
    let mut ev = model.evaluator(Overrides::new());
    let t0 = Instant::now();
    for i in 1..=200u32 {
        let _ = ev.value(m, 1, i);
    }
    let took = t0.elapsed();
    assert_eq!(ev.scanned_positions(), 0, "constants must not be visited");
    assert!(took.as_millis() < 1000, "200 range operands took {took:?}");
}

#[test]
fn range_with_formula_cells_still_waits_for_dependencies() {
    let m = book(&[
        ("A1", "=B1*2"),
        ("B1", "=C1+1"),
        ("C1", "5"),
        ("A2", "=A1+1"),
        ("A3", "7"),
        ("D1", "=SUM(A1:A3)"),
    ]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 4, 1), num(12.0 + 13.0 + 7.0));
    assert_eq!(ev.evaluated_cells(), 4);
    assert_eq!(ev.scanned_positions(), 4);
    assert!(ev.diagnostics().is_empty());
}

#[test]
fn range_cycle_through_formula_cells_is_detected() {
    let m = book(&[("A1", "=1"), ("A2", "=SUM(A1:A3)+1"), ("A3", "=A2")]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 1, 2), err(ExcelError::Ref));
    assert!(
        ev.diagnostics()
            .iter()
            .any(|d| matches!(d, Diagnostic::Cycle { .. }))
    );
    assert_eq!(ev.value(s, 1, 3), err(ExcelError::Ref));
}

#[test]
fn override_beyond_used_range_is_included_in_whole_column_sum() {
    let cells: Vec<(String, String)> = (1..=10).map(|r| (format!("A{r}"), "1".into())).collect();
    let mut cells: Vec<(&str, &str)> = cells
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    cells.push(("B1", "=SUM(A:A)"));
    cells.push(("B2", "=SUM(11:11)"));
    let m = book(&cells);
    let s = m.sheet_id(S).unwrap();
    assert_eq!(m.evaluator(Overrides::new()).value(s, 2, 1), num(10.0));
    let o = Overrides::from_iter([((s, 1, 11), num(100.0)), ((s, 5, 2), num(1.0))]);
    let mut ev = m.evaluator(o);
    assert_eq!(ev.value(s, 2, 1), num(110.0));
    assert_eq!(ev.value(s, 2, 2), num(100.0));
}

#[test]
fn foreign_sheet_id_does_not_panic() {
    let mut other = ModelBuilder::new();
    other.add_sheet("a");
    let foreign = other.add_sheet("b");
    let m = book(&[("A1", "1")]);
    assert_eq!(m.used_range(foreign), (0, 0));
    assert_eq!(m.cached(foreign, 1, 1), None);
    assert_eq!(m.sheet_name(foreign), None);
    assert_eq!(
        m.evaluator(Overrides::new()).value(foreign, 1, 1),
        Value::Empty
    );
    let mut b = ModelBuilder::new();
    b.set_constant(foreign, 1, 1, num(1.0));
    b.set_formula(foreign, 1, 2, "1", None).unwrap();
    // the cells that would be lost are reported, not dropped
    assert!(matches!(
        b.build(),
        Err(ModelError::ForeignSheet { sheet: 1, .. })
    ));
}
