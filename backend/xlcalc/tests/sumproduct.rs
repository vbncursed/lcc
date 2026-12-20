#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;
use common::*;
use xlcalc::ExcelError;

#[test]
fn sumproduct_treats_text_as_zero() {
    let cells = [
        ("A1", "2"),
        ("A2", "x"),
        ("A3", "4"),
        ("B1", "3"),
        ("B2", "5"),
        ("B3", "TRUE"),
        ("C1", "10"),
        ("C2", "20"),
        ("C3", "30"),
    ];
    assert_eq!(eval_in(&cells, "SUMPRODUCT(A1:A3,B1:B3)"), num(6.0));
    assert_eq!(eval_in(&cells, "SUMPRODUCT(A1:A3,B1:B3,C1:C3)"), num(60.0));
    assert_eq!(eval_in(&cells, "SUMPRODUCT(A1:A3)"), num(6.0));
    assert_eq!(eval_in(&cells, "SUMPRODUCT(C1:C3,C1:C3)"), num(1400.0));
    assert_eq!(eval("SUMPRODUCT(2,3)"), num(6.0));
    let e = [("A1", "1"), ("A2", "#N/A"), ("B1", "1"), ("B2", "1")];
    assert_eq!(eval_in(&e, "SUMPRODUCT(A1:A2,B1:B2)"), err(ExcelError::Na));
}

#[test]
fn sumproduct_shape_mismatch_is_value_error() {
    let cells = [
        ("A1", "1"),
        ("A2", "2"),
        ("B1", "1"),
        ("B2", "2"),
        ("B3", "3"),
    ];
    assert_eq!(
        eval_in(&cells, "SUMPRODUCT(A1:A2,B1:B3)"),
        err(ExcelError::Value)
    );
    assert_eq!(
        eval_in(&cells, "SUMPRODUCT(A1:A2,B1:C2)"),
        err(ExcelError::Value)
    );
    assert_eq!(
        eval_in(&cells, "SUMPRODUCT(A1:A2,3)"),
        err(ExcelError::Value)
    );
}
