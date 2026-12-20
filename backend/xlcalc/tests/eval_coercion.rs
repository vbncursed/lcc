#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::unreadable_literal,
    clippy::assert_is_empty
)]

mod common;
use common::*;
use xlcalc::{ExcelError, Value};

#[test]
fn empty_cell_is_zero_in_arithmetic_and_empty_text_in_concat() {
    assert_eq!(eval("A1+5"), num(5.0));
    assert_eq!(eval("A1*5"), num(0.0));
    assert_eq!(eval("-A1"), num(0.0));
    assert_eq!(eval("A1&\"x\""), text("x"));
    assert_eq!(eval("CONCATENATE(A1,\"a\",B1)"), text("a"));
    assert_eq!(eval("A1=0"), Value::Bool(true));
    assert_eq!(eval("A1=\"\""), Value::Bool(true));
    assert_eq!(eval("A1=FALSE"), Value::Bool(true));
    assert_eq!(eval("A1=B1"), Value::Bool(true));
    assert_eq!(eval("A1<1"), Value::Bool(true));
}

#[test]
fn numeric_text_is_coerced_in_arithmetic() {
    assert_eq!(eval("\"3\"+4"), num(7.0));
    assert_eq!(eval("\" 2.5 \"*2"), num(5.0));
    assert_eq!(eval("\"1e2\"+0"), num(100.0));
    assert_eq!(eval("\"-7\"-1"), num(-8.0));
    assert_eq!(eval("\"50%\"+0"), num(0.5));
    assert_eq!(eval_in(&[("A1", "'12")], "A1+1"), num(13.0));
}

#[test]
fn non_numeric_text_in_arithmetic_is_value_error() {
    assert_eq!(eval("\"abc\"+1"), err(ExcelError::Value));
    assert_eq!(eval("\"\"+1"), err(ExcelError::Value));
    assert_eq!(eval("1-\"x\""), err(ExcelError::Value));
    assert_eq!(eval("\"inf\"+1"), err(ExcelError::Value));
    assert_eq!(eval("\"nan\"+1"), err(ExcelError::Value));
    assert_eq!(eval("-\"x\""), err(ExcelError::Value));
    assert_eq!(eval("\"x\"%"), err(ExcelError::Value));
    // errors propagate, leftmost wins
    assert_eq!(eval("#N/A+\"x\""), err(ExcelError::Na));
    // an error operand is propagated before text coercion of the other side
    assert_eq!(eval("\"x\"+#N/A"), err(ExcelError::Na));
    assert_eq!(eval("#REF!+#N/A"), err(ExcelError::Ref));
    assert_eq!(eval("1&#NAME?"), err(ExcelError::Name));
    assert_eq!(eval("#N/A=1"), err(ExcelError::Na));
}

#[test]
fn text_comparison_is_case_insensitive() {
    assert_eq!(eval("\"ABC\"=\"abc\""), Value::Bool(true));
    assert_eq!(eval("\"ABC\"<>\"abc\""), Value::Bool(false));
    assert_eq!(eval("\"a\"<\"B\""), Value::Bool(true));
    assert_eq!(eval("\"Привет\"=\"привет\""), Value::Bool(true));
    assert_eq!(eval("\"b\">=\"A\""), Value::Bool(true));
    assert_eq!(eval("\"a\"<=\"A\""), Value::Bool(true));
}

#[test]
fn type_ordering_number_text_bool() {
    assert_eq!(eval("1<\"a\""), Value::Bool(true));
    assert_eq!(eval("\"a\"<TRUE"), Value::Bool(true));
    assert_eq!(eval("1<TRUE"), Value::Bool(true));
    assert_eq!(eval("9999>\"a\""), Value::Bool(false));
    assert_eq!(eval("TRUE>\"zzz\""), Value::Bool(true));
    assert_eq!(eval("FALSE<TRUE"), Value::Bool(true));
    assert_eq!(eval("1=\"1\""), Value::Bool(false));
    assert_eq!(eval("1=TRUE"), Value::Bool(false));
    assert_eq!(eval("2>=1"), Value::Bool(true));
    assert_eq!(eval("2<>2"), Value::Bool(false));
}

#[test]
fn boolean_arithmetic() {
    assert_eq!(eval("TRUE+TRUE"), num(2.0));
    assert_eq!(eval("FALSE+5"), num(5.0));
    assert_eq!(eval("TRUE*7"), num(7.0));
    assert_eq!(eval("-TRUE"), num(-1.0));
    assert_eq!(eval("TRUE&\"x\""), text("TRUEx"));
    assert_eq!(eval("FALSE&1"), text("FALSE1"));
}

#[test]
fn concatenate_formats_numbers_like_excel_general() {
    assert_eq!(eval("CONCATENATE(40)"), text("40"));
    assert_eq!(eval("CONCATENATE(0.5,\"|\",40)"), text("0.5|40"));
    assert_eq!(eval("CONCATENATE(1234567890123)"), text("1234567890123"));
    assert_eq!(eval("0.1+0.2&\"\""), text("0.3"));
    assert_eq!(eval("CONCATENATE(\"a\",1,TRUE)"), text("a1TRUE"));
    assert_eq!(eval("1/3&\"\""), text("0.333333333333333"));
    assert_eq!(eval("-0.5&\"\""), text("-0.5"));
    assert_eq!(eval("0*-1&\"\""), text("0"));
    assert_eq!(eval("CONCATENATE(A1:A2)"), err(ExcelError::Value));
}

#[test]
fn number_to_text_table() {
    let t = |x: f64| Value::Number(x).to_excel_text();
    let cases: &[(f64, &str)] = &[
        (0.0, "0"),
        (-0.0, "0"),
        (40.0, "40"),
        (-40.0, "-40"),
        (0.5, "0.5"),
        (-0.25, "-0.25"),
        (0.1 + 0.2, "0.3"),
        (1.0 / 3.0, "0.333333333333333"),
        (2.0 / 3.0, "0.666666666666667"),
        (123_456.789, "123456.789"),
        (1_234_567_890_123.0, "1234567890123"),
        (100_000_000_000.0, "100000000000"),
        (123_456_789_012_345.0, "123456789012345"),
        (1e15, "1E+15"),
        (1_234_567_890_123_456.0, "1.23456789012346E+15"),
        (-1.5e20, "-1.5E+20"),
        (1e100, "1E+100"),
        (0.0001, "0.0001"),
        (0.000_123_4, "0.0001234"),
        (0.000_01, "1E-05"),
        (1.5e-7, "1.5E-07"),
        (-2.5e-10, "-2.5E-10"),
        (1e-100, "1E-100"),
        (0.999_999_999_999_999_9, "1"),
        (99.999_999_999_999_99, "100"),
        (17.0 / 4.0, "4.25"),
        (1e14, "100000000000000"),
    ];
    for &(x, want) in cases {
        assert_eq!(t(x), want, "for {x:e}");
    }
    assert_eq!(Value::Bool(true).to_excel_text(), "TRUE");
    assert_eq!(Value::Bool(false).to_excel_text(), "FALSE");
    assert_eq!(Value::Empty.to_excel_text(), "");
    assert_eq!(Value::Text("q".into()).to_excel_text(), "q");
    assert_eq!(Value::Error(ExcelError::Na).to_excel_text(), "#N/A");
}
