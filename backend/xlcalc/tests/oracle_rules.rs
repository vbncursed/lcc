//! Excel rules found by the whole-workbook oracle (task 6).
#![allow(clippy::unwrap_used)]

mod common;
use common::*;
use xlcalc::Value;

#[test]
fn formula_pointing_at_a_blank_cell_yields_zero() {
    // A formula cell never holds "blank": `=B1` with an empty B1 shows 0.
    assert_eq!(eval_in(&[("A1", "=B1")], "A1"), num(0.0));
    assert_eq!(eval_in(&[("A1", "=B1"), ("A2", "=A1")], "A2"), num(0.0));
    assert_eq!(eval_in(&[("A1", "=IF(1=1,B1,5)")], "A1"), num(0.0));
    // Text stays text, including the empty string.
    assert_eq!(
        eval_in(&[("A1", "=B1&\"\"")], "A1"),
        Value::Text(String::new())
    );
    assert_eq!(eval("\"\""), Value::Text(String::new()));
}

fn lookup_book() -> Vec<(&'static str, &'static str)> {
    // B1 is truly blank (the empty source is skipped by the helper below).
    vec![("A1", "k"), ("A2", "z"), ("B2", "1")]
}

#[test]
fn vlookup_landing_on_blank_cell_is_zero_at_cell_level() {
    assert_eq!(
        eval_in(&lookup_book(), "VLOOKUP(\"k\",A1:B2,2,0)"),
        num(0.0)
    );
}

#[test]
fn vlookup_landing_on_blank_cell_is_empty_text_in_concatenation() {
    assert_eq!(
        eval_in(&lookup_book(), "VLOOKUP(\"k\",A1:B2,2,0)&\"\""),
        Value::Text(String::new())
    );
}

#[test]
fn vlookup_landing_on_blank_cell_equals_empty_string() {
    assert_eq!(
        eval_in(&lookup_book(), "VLOOKUP(\"k\",A1:B2,2,0)=\"\""),
        Value::Bool(true)
    );
}
