#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::unreadable_literal,
    clippy::assert_is_empty
)]

mod common;
use common::*;
use xlcalc::{Diagnostic, ExcelError, ModelBuilder, ModelError, Overrides, ParseError};

#[test]
fn division_by_zero_is_div0() {
    assert_eq!(eval("1/0"), err(ExcelError::DivZero));
    assert_eq!(eval("1/A1"), err(ExcelError::DivZero));
    assert_eq!(eval("0/0"), err(ExcelError::DivZero));
    assert_eq!(eval("1/\"0\""), err(ExcelError::DivZero));
    assert_eq!(eval("1/0+#N/A"), err(ExcelError::DivZero));
    assert_eq!(eval("5/2"), num(2.5));
}

#[test]
fn power_edge_cases() {
    assert_eq!(eval("2^10"), num(1024.0));
    assert_eq!(eval("4^0.5"), num(2.0));
    assert_eq!(eval("(-8)^2"), num(64.0));
    assert_eq!(eval("(-8)^3"), num(-512.0));
    assert_eq!(eval("(-8)^0.5"), err(ExcelError::Num));
    assert_eq!(eval("0^0"), err(ExcelError::Num));
    assert_eq!(eval("0^2"), num(0.0));
    assert_eq!(eval("0^-1"), err(ExcelError::DivZero));
    assert_eq!(eval("10^400"), err(ExcelError::Num));
    assert_eq!(eval("2^-2"), num(0.25));
    assert_eq!(eval("5^0"), num(1.0));
}

#[test]
fn overflow_is_num_error() {
    assert_eq!(eval("1E300*1E300"), err(ExcelError::Num));
}

#[test]
fn formula_cycle_gives_error_and_diagnostic() {
    let m = book(&[
        ("A1", "=B1+1"),
        ("B1", "=A1+1"),
        ("C1", "=C1"),
        ("D1", "=A1+5"),
    ]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 1, 1), err(ExcelError::Ref));
    assert!(!ev.diagnostics().is_empty());
    assert!(matches!(ev.diagnostics()[0], Diagnostic::Cycle { .. }));
    assert_eq!(ev.value(s, 3, 1), err(ExcelError::Ref));
    assert_eq!(ev.value(s, 4, 1), err(ExcelError::Ref));
    // cycle through a range
    let m = book(&[("A1", "=SUM(A1:A3)")]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 1, 1), err(ExcelError::Ref));
    assert_eq!(ev.diagnostics().len(), 1);
}

#[test]
fn errors_stored_as_values_propagate_through_cells() {
    let m = book(&[("A1", "#N/A"), ("B1", "=A1+1"), ("C1", "=B1&\"x\"")]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 3, 1), err(ExcelError::Na));
    assert!(ev.diagnostics().is_empty());
}

#[test]
fn unknown_sheet_is_model_error() {
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("Main");
    b.set_formula(s, 1, 1, "Missing!A1+1", None).unwrap();
    match b.build() {
        Err(ModelError::UnknownSheet { from_sheet, name }) => {
            assert_eq!(from_sheet, "Main");
            assert_eq!(name, "Missing");
        }
        Ok(_) => panic!("expected an error"),
        Err(other) => panic!("unexpected error: {other}"),
    }
    // a sheet added after the formula is fine
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("Main");
    b.set_formula(s, 1, 1, "Later!A1", None).unwrap();
    let l = b.add_sheet("Later");
    b.set_constant(l, 1, 1, num(3.0));
    let m = b.build().unwrap();
    assert_eq!(m.evaluator(Overrides::new()).value(s, 1, 1), num(3.0));
}

#[test]
fn parse_and_arity_errors_surface_in_set_formula() {
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("S");
    assert!(b.set_formula(s, 1, 1, "FOO(1)", None).is_err());
    assert!(b.set_formula(s, 1, 1, "1+", None).is_err());
    assert_eq!(
        b.set_formula(s, 1, 1, "ROUND(1)", None)
            .unwrap_err()
            .to_string(),
        "wrong number of arguments for ROUND: 1"
    );
    assert!(matches!(
        b.set_formula(s, 1, 1, "IF(1,2,3,4)", None),
        Err(ParseError::Arity { func: "IF", got: 4 })
    ));
    assert!(b.set_formula(s, 1, 1, "ROUND(1,2)", None).is_ok());
}

#[test]
fn lookup_in_an_empty_table_is_not_available() {
    let v = eval("VLOOKUP(1,A1:B2,2,0)");
    assert_eq!(v, xlcalc::Value::Error(xlcalc::ExcelError::Na));
}

#[test]
fn model_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<xlcalc::Model>();
}
