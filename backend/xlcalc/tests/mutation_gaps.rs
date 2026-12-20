//! Behaviour pinned by the mutation run: each test fails if the named piece of
//! the evaluator, printer, name substitution or row deletion is altered.

#![allow(clippy::unwrap_used)]

mod common;
use common::*;
use xlcalc::addr::parse_a1;
use xlcalc::{
    BinOp, ExcelError, Expr, Func, ModelBuilder, Overrides, Value, delete_row, parse,
    referenced_sheets, substitute_names, to_formula,
};

fn err(e: ExcelError) -> Value {
    Value::Error(e)
}

fn close(v: &Value, want: f64) {
    match v {
        Value::Number(n) => assert!((n - want).abs() <= want.abs() * 1e-6, "{n} vs {want}"),
        other => panic!("{other:?}"),
    }
}

// --- coerce ------------------------------------------------------------------

#[test]
fn zero_to_a_fractional_power_is_zero_negative_base_is_num_error() {
    assert_eq!(eval("0^0.5"), num(0.0));
    assert_eq!(eval("0^2"), num(0.0));
    assert_eq!(eval("(-8)^(1/3)"), err(ExcelError::Num));
    assert_eq!(eval("(-2)^2"), num(4.0));
    assert_eq!(eval("0^0"), err(ExcelError::Num));
    assert_eq!(eval("0^-1"), err(ExcelError::DivZero));
}

#[test]
fn numbers_compare_on_fifteen_significant_digits_even_above_1e15() {
    assert_eq!(eval("1234567890123456=1234567890123457"), Value::Bool(true));
    assert_eq!(eval("0.1+0.2=0.3"), Value::Bool(true));
    assert_eq!(eval("1234567890123=1234567890124"), Value::Bool(false));
}

#[test]
fn cancellation_snap_applies_to_final_sum_and_difference_only_when_it_cancels() {
    assert_eq!(eval("0.1+0.2+(-0.3)"), num(0.0));
    assert_eq!(eval("-0.1-0.2-(-0.3)"), num(0.0));
    assert_eq!(eval("0.5-0.4-0.1"), num(0.0));
    // same-sign sum and opposite-sign difference never cancel
    close(&eval("1e-20+1e-20"), 2e-20);
    close(&eval("1e-20-(-1e-20)"), 2e-20);
    // the leftover is far above 2^-49 of the operands, so it stays
    close(&eval("0.001-0.0009999999999"), 1e-13);
}

// --- names -------------------------------------------------------------------

#[test]
fn substitution_leaves_references_booleans_and_error_literals_alone() {
    let sub = |f: &str| substitute_names(f, &|_| Some("X".to_owned())).unwrap();
    assert_eq!(sub("A1+$B$2+F:G+$H:$I+Total"), "A1+$B$2+F:G+$H:$I+X");
    assert_eq!(sub("TRUE+FALSE+true+Total"), "TRUE+FALSE+true+X");
    assert_eq!(sub("#DIV/0!+Total"), "#DIV/0!+X");
    assert_eq!(sub("#N/A+#REF!+Total"), "#N/A+#REF!+X");
    assert_eq!(sub("#+Total"), "#+X");
    // a number runs through its letters and dots: `1E` is not the name `E`
    assert_eq!(sub("1E+5+12Total+Total"), "1E+5+12Total+X");
    assert_eq!(sub("Total(1)+Sheet!A1+Total"), "Total(1)+Sheet!A1+X");
}

#[test]
fn referenced_sheets_look_through_unary_and_percent() {
    let sheets = |f: &str| referenced_sheets(f).unwrap();
    assert_eq!(sheets("-Other!A1"), ["Other"]);
    assert_eq!(sheets("Other!A1%"), ["Other"]);
    assert_eq!(sheets("+(-P!A1:B2)+Q!A1%"), ["P", "Q"]);
}

#[test]
fn has_references_look_through_unary_percent_and_calls() {
    assert!(xlcalc::has_references("-A1").unwrap());
    assert!(xlcalc::has_references("A1%").unwrap());
    assert!(!xlcalc::has_references("-1%+SUM(2,3)").unwrap());
}

// --- print -------------------------------------------------------------------

#[test]
fn sheet_names_are_quoted_only_when_needed() {
    for plain in ["Plain!A1", "_x!A1", "Ёж2!A1"] {
        assert_eq!(to_formula(&parse(plain).unwrap()), plain);
    }
    for quoted in [
        "'1abc'!A1",
        "'TRUE'!A1",
        "'false'!A1",
        "'A1'!B2",
        "'a b'!A1",
        "'it''s'!A1",
        "'a-b'!A1",
    ] {
        assert_eq!(to_formula(&parse(quoted).unwrap()), quoted);
    }
}

// --- ast ---------------------------------------------------------------------

#[test]
fn dropping_deep_binary_and_call_chains_does_not_overflow_the_stack() {
    let n = 200_000;
    let mut e = Expr::Number(1.0);
    for _ in 0..n {
        e = Expr::Binary(BinOp::Add, Box::new(e), Box::new(Expr::Number(1.0)));
    }
    drop(e);
    let mut e = Expr::Number(1.0);
    for _ in 0..n {
        e = Expr::Call(Func::Sum, vec![e]);
    }
    drop(e);
    let mut e = Expr::Number(1.0);
    for _ in 0..n {
        e = Expr::Binary(BinOp::Add, Box::new(Expr::Number(1.0)), Box::new(e));
    }
    drop(e);
}

// --- translate ---------------------------------------------------------------

#[test]
fn delete_row_moves_ranges_of_the_target_sheet_only() {
    let d = |f: &str, row: u32| delete_row(f, "Own", "Target", row).unwrap();
    assert_eq!(d("SUM(Other!A1:A5)", 2), "SUM(Other!A1:A5)");
    assert_eq!(d("SUM(A1:A5)", 2), "SUM(A1:A5)", "unqualified is Own's");
    assert_eq!(d("SUM(Other!1:5)", 2), "SUM(Other!1:5)");
    assert_eq!(d("SUM(Target!A1:A5)", 2), "SUM(Target!A1:A4)");
    assert_eq!(d("SUM(Target!A4:A8)", 3), "SUM(Target!A3:A7)");
    assert_eq!(d("SUM(Target!A2:A5)", 2), "SUM(Target!A2:A4)");
    assert_eq!(d("SUM(Target!4:8)", 3), "SUM(Target!3:7)");
    assert_eq!(d("Target!A3", 3), "#REF!");
    assert_eq!(d("Target!A4+Other!A4", 3), "Target!A3+Other!A4");
}

// --- addr --------------------------------------------------------------------

#[test]
fn row_numbers_are_plain_digits() {
    assert_eq!(parse_a1("A+5"), None);
    assert_eq!(parse_a1("A5"), Some((1, 5)));
}

// --- model and evaluator -----------------------------------------------------

#[test]
fn sheet_names_and_evaluated_cells_are_reported() {
    let m = book(&[("A1", "2"), ("B1", "=A1*2"), ("C1", "=B1+1"), ("D1", "=A1")]);
    let s = m.sheet_id(S).unwrap();
    assert_eq!(m.sheet_name(s), Some(S));
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.evaluated_cell_ids().count(), 0);
    assert_eq!(ev.value(s, 3, 1), num(5.0));
    let done: Vec<_> = ev.evaluated_cell_ids().collect();
    assert_eq!(done, [(s, 2, 1), (s, 3, 1)], "D1 was never needed");
}

#[test]
fn one_cell_ranges_act_as_a_value_larger_ones_do_not() {
    let c = [("A1", "5"), ("A2", "6"), ("B1", "7")];
    assert_eq!(eval_in(&c, "A1:A1+1"), num(6.0));
    assert_eq!(eval_in(&c, "A1:A2+1"), err(ExcelError::Value));
    assert_eq!(eval_in(&c, "A1:B1+1"), err(ExcelError::Value));
    assert_eq!(eval_in(&c, "SUM(+A1:A2)"), err(ExcelError::Value));
    assert_eq!(eval_in(&c, "+A1"), num(5.0));
}

#[test]
fn ranges_to_sheets_added_after_the_formula_resolve() {
    let mut builder = ModelBuilder::new();
    let sheet = builder.add_sheet("S");
    let (col, row) = parse_a1("A1").unwrap();
    builder
        .set_formula(sheet, col, row, "SUM(Later!A1:A3)+Later!A1", None)
        .unwrap();
    let later = builder.add_sheet("Later");
    for (i, v) in [1.0, 2.0, 3.0].into_iter().enumerate() {
        let at = u32::try_from(i).unwrap() + 1;
        builder.set_constant(later, 1, at, Value::Number(v));
    }
    let m = builder.build().unwrap();
    assert_eq!(
        m.evaluator(Overrides::new()).value(sheet, col, row),
        num(7.0)
    );
}

#[test]
fn only_aggregates_skip_text_cells_given_by_reference() {
    let c = [("A1", "'x"), ("B1", "4")];
    assert_eq!(eval_in(&c, "SUM(A1,B1)"), num(4.0));
    assert_eq!(eval_in(&c, "ABS(A1)"), err(ExcelError::Value));
    assert_eq!(eval_in(&c, "ROUND(A1,0)"), err(ExcelError::Value));
}

#[test]
fn lookup_reads_the_last_row_and_reports_columns_outside_the_table() {
    let t = [
        ("A1", "1"),
        ("B1", "10"),
        ("A2", "2"),
        ("B2", "20"),
        ("A3", "3"),
        ("B3", "30"),
        ("A4", "4"),
        ("B4", "40"),
    ];
    assert_eq!(eval_in(&t, "VLOOKUP(4,A1:B4,2,0)"), num(40.0));
    assert_eq!(eval_in(&t, "VLOOKUP(1,A1:B4,2,0)"), num(10.0));
    assert_eq!(eval_in(&t, "VLOOKUP(5,A1:B4,2,0)"), err(ExcelError::Na));
    assert_eq!(eval_in(&t, "VLOOKUP(2,A1:B4,3,0)"), err(ExcelError::Ref));
    assert_eq!(eval_in(&t, "VLOOKUP(2,A1:B4,1,0)"), num(2.0));
    assert_eq!(eval_in(&t, "VLOOKUP(2,A2:B2,2,0)"), num(20.0));
    assert_eq!(
        eval_in(&t, "VLOOKUP(2,A2:B2,2,0)+VLOOKUP(2,A3:B3,2,0)"),
        err(ExcelError::Na)
    );
}

#[test]
fn a_single_cell_is_not_a_lookup_table_but_whole_rows_are_cut_to_the_used_columns() {
    let c = [("A1", "1"), ("B1", "5")];
    assert_eq!(eval_in(&c, "VLOOKUP(1,A1,1,0)"), err(ExcelError::Value));
    assert_eq!(eval_in(&c, "HLOOKUP(1,A1,1,0)"), err(ExcelError::Value));
    assert_eq!(eval_in(&c, "VLOOKUP(1,1:1,2,0)"), num(5.0));
    // the used range ends at column Z (the formula's own cell)
    assert_eq!(eval_in(&c, "VLOOKUP(1,1:1,30,0)"), err(ExcelError::Ref));
}

fn two_sheets(cells: &[(&str, &str)], formula: &str) -> (xlcalc::Model, xlcalc::SheetId) {
    let mut builder = ModelBuilder::new();
    let data = builder.add_sheet("D");
    let calc = builder.add_sheet("C");
    for (a, src) in cells {
        put(&mut builder, data, a, src);
    }
    put(&mut builder, calc, "A1", formula);
    (builder.build().unwrap(), calc)
}

#[test]
fn whole_column_of_an_empty_sheet_is_empty() {
    let (m, calc) = two_sheets(&[], "=SUM(D!A:A)+AVERAGE(D!A:A,1)");
    assert_eq!(m.evaluator(Overrides::new()).value(calc, 1, 1), num(1.0));
}

#[test]
fn big_sparse_ranges_visit_cells_row_major_and_honour_overrides_of_their_sheet() {
    let cells = [
        ("A1", "1"),
        ("B3", "#DIV/0!"),
        ("C2", "#N/A"),
        ("A30", "30"),
    ];
    // Far more cells than the range holds rows of data: the sparse path runs.
    let (m, calc) = two_sheets(&cells, "=SUM(D!A1:Z1000000)");
    let first_error = m.evaluator(Overrides::new()).value(calc, 1, 1);
    assert_eq!(first_error, err(ExcelError::Na), "C2 comes before B3");
    let (m, calc) = two_sheets(&[("A1", "1"), ("A30", "30")], "=SUM(D!A1:Z1000000)");
    assert_eq!(m.evaluator(Overrides::new()).value(calc, 1, 1), num(31.0));
    let data = m.sheet_id("D").unwrap();
    let mut ov = Overrides::new();
    ov.insert((data, 2, 2), num(100.0)); // inside the range, no cell there
    ov.insert((data, 30, 1), num(1000.0)); // right of Z: outside
    ov.insert((calc, 3, 3), num(10_000.0)); // inside by position, other sheet
    assert_eq!(m.evaluator(ov).value(calc, 1, 1), num(131.0));
    // The whole grid at once must not be walked cell by cell.
    let (m, calc) = two_sheets(&[("A1", "2")], "=SUM(D!A1:XFD1048576)");
    assert_eq!(m.evaluator(Overrides::new()).value(calc, 1, 1), num(2.0));
}
