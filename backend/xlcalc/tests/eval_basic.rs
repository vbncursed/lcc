#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::unreadable_literal,
    clippy::assert_is_empty
)]

mod common;
use common::*;
use std::thread;
use xlcalc::addr::parse_a1;
use xlcalc::{ExcelError, ModelBuilder, Overrides, Value};

#[test]
fn if_evaluates_only_chosen_branch() {
    // The untaken branches hold a real cycle (B1), an error (C1) and a range
    // over both; none of them may be evaluated or reported.
    let m = book(&[
        ("A1", "=IF(TRUE,1,SUM(B1:C1))"),
        ("B1", "=B1+1"),
        ("C1", "=1/0"),
        ("D1", "=IF(FALSE,SUM(B1:C1),7)"),
        ("E1", "=IF(TRUE,\"ok\",B1)"),
    ]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 1, 1), num(1.0));
    assert_eq!(ev.value(s, 4, 1), num(7.0));
    assert_eq!(ev.value(s, 5, 1), text("ok"));
    assert!(ev.diagnostics().is_empty());
    assert_eq!(ev.evaluated_cells(), 3);
    // cond rules
    assert_eq!(eval("IF(\"x\",1,2)"), err(ExcelError::Value));
    assert_eq!(eval("IF(0,1)"), Value::Bool(false));
    assert_eq!(eval("IF(1/0,1,2)"), err(ExcelError::DivZero));
    assert_eq!(eval("IF(2,\"y\",\"n\")"), text("y"));
}

#[test]
fn and_or_follow_excel_rules_for_text_and_ranges() {
    let cells = [
        ("A1", "'x"),
        ("A2", "TRUE"),
        ("A3", "1"),
        ("B1", "'y"),
        ("C1", "#N/A"),
    ];
    assert_eq!(eval_in(&cells, "AND(A1:A3)"), Value::Bool(true));
    assert_eq!(eval_in(&cells, "OR(A1:A3)"), Value::Bool(true));
    assert_eq!(eval_in(&cells, "AND(A1,A2)"), Value::Bool(true));
    assert_eq!(eval_in(&cells, "AND(A1:B1)"), err(ExcelError::Value));
    assert_eq!(eval_in(&cells, "OR(B9:C9)"), err(ExcelError::Value));
    assert_eq!(eval("AND(\"x\",TRUE)"), err(ExcelError::Value));
    assert_eq!(eval("AND(TRUE,0)"), Value::Bool(false));
    assert_eq!(eval("OR(FALSE,0,2)"), Value::Bool(true));
    assert_eq!(eval("OR(FALSE,0)"), Value::Bool(false));
    // all arguments are evaluated; the first error wins
    assert_eq!(eval("OR(TRUE,1/0)"), err(ExcelError::DivZero));
    assert_eq!(eval_in(&cells, "AND(FALSE,C1)"), err(ExcelError::Na));
}

#[test]
fn sum_ignores_text_and_empty_in_ranges_and_propagates_errors() {
    let cells = [
        ("A1", "1"),
        ("A2", "'x"),
        ("A4", "TRUE"),
        ("A5", "2.5"),
        ("B1", "#N/A"),
        ("B2", "#DIV/0!"),
    ];
    assert_eq!(eval_in(&cells, "SUM(A1:A5)"), num(3.5));
    assert_eq!(eval_in(&cells, "SUM(A2)"), num(0.0));
    assert_eq!(eval_in(&cells, "SUM(A1:A5,10)"), num(13.5));
    assert_eq!(eval_in(&cells, "SUM(B1:B2)"), err(ExcelError::Na));
    assert_eq!(eval_in(&cells, "SUM(A1,B2)"), err(ExcelError::DivZero));
    // direct arguments are coerced
    assert_eq!(eval("SUM(\"3\",TRUE,2)"), num(6.0));
    assert_eq!(eval("SUM(\"a\",2)"), err(ExcelError::Value));
}

#[test]
fn whole_column_sum_is_bounded_by_used_range() {
    let cells = [("A1", "1"), ("A3", "2"), ("A200", "4"), ("B1", "100")];
    assert_eq!(eval_in(&cells, "SUM(A:A)"), num(7.0));
    assert_eq!(eval_in(&cells, "SUM(A:B)"), num(107.0));
    assert_eq!(eval_in(&cells, "SUM(1:1)"), num(101.0));
    assert_eq!(eval_in(&cells, "SUM($A$1:A3)"), num(3.0));
    assert_eq!(eval_in(&cells, "SUM(A3:A1)"), num(3.0));
}

#[test]
fn average_without_numbers_is_div0() {
    let cells = [("A1", "'x"), ("A2", "TRUE"), ("B1", "2"), ("B2", "4")];
    assert_eq!(eval_in(&cells, "AVERAGE(A1:A3)"), err(ExcelError::DivZero));
    assert_eq!(eval_in(&cells, "AVERAGE(B1:B2)"), num(3.0));
    assert_eq!(eval_in(&cells, "AVERAGE(B1:B2,6)"), num(4.0));
    assert_eq!(eval("AVERAGE(TRUE,3)"), num(2.0));
}

#[test]
fn roundup_rounds_away_from_zero() {
    assert_eq!(eval("ROUNDUP(-1.2,0)"), num(-2.0));
    assert_eq!(eval("ROUNDUP(1.2,0)"), num(2.0));
    assert_eq!(eval("ROUNDUP(2.0001,3)"), num(2.001));
    assert_eq!(eval("ROUNDUP(2,3)"), num(2.0));
    assert_eq!(eval("ROUNDUP(123456,-2)"), num(123500.0));
    assert_eq!(eval("ROUNDUP(-123401,-2)"), num(-123500.0));
    assert_eq!(eval("ROUNDUP(0.0001,-1)"), num(10.0));
    assert_eq!(eval("ROUNDUP(0,2)"), num(0.0));
    assert_eq!(eval("ROUNDUP(3.14159,2.9)"), num(3.15));
    assert_eq!(eval("ROUNDUP(0.1+0.2,1)"), num(0.3));
}

#[test]
fn round_half_away_from_zero() {
    assert_eq!(eval("ROUND(2.5,0)"), num(3.0));
    assert_eq!(eval("ROUND(-2.5,0)"), num(-3.0));
    assert_eq!(eval("ROUND(0.5,0)"), num(1.0));
    assert_eq!(eval("ROUND(2.675,2)"), num(2.68));
    assert_eq!(eval("ROUND(1.005,2)"), num(1.01));
    assert_eq!(eval("ROUND(1234.5678,-2)"), num(1200.0));
    assert_eq!(eval("ROUND(1250,-2)"), num(1300.0));
    assert_eq!(eval("ROUND(0.4,0)"), num(0.0));
    assert_eq!(eval("ROUND(0.4,-3)"), num(0.0));
    assert_eq!(eval("ROUND(99.995,2)"), num(100.0));
    assert_eq!(eval("ROUND(\"2.5\",0)"), num(3.0));
}

#[test]
fn abs_works() {
    assert_eq!(eval("ABS(-3)"), num(3.0));
    assert_eq!(eval("ABS(\"-3\")"), num(3.0));
    assert_eq!(eval("ABS(\"q\")"), err(ExcelError::Value));
}

#[test]
fn right_returns_last_chars() {
    assert_eq!(eval("RIGHT(\"abcdef\",2)"), text("ef"));
    assert_eq!(eval("RIGHT(\"abc\")"), text("c"));
    assert_eq!(eval("RIGHT(\"abc\",10)"), text("abc"));
    assert_eq!(eval("RIGHT(\"abc\",0)"), text(""));
    assert_eq!(eval("RIGHT(12345,2)"), text("45"));
    assert_eq!(eval("RIGHT(\"abc\",-1)"), err(ExcelError::Value));
    assert_eq!(eval("RIGHT(\"привет\",3)"), text("вет"));
    assert_eq!(eval_in(&[], "RIGHT(A1,2)"), text(""));
}

#[test]
fn percent_literal_divides_by_100() {
    assert_eq!(eval("50%"), num(0.5));
    assert_eq!(eval("200*5%"), num(10.0));
    assert_eq!(eval("2%%"), num(0.0002));
    assert_eq!(eval_in(&[("A1", "30")], "A1%"), num(0.3));
}

#[test]
fn operators_follow_precedence_and_ieee() {
    assert_eq!(eval("2+3*4"), num(14.0));
    assert_eq!(eval("-2^2"), num(4.0));
    assert_eq!(eval("2^3^2"), num(64.0));
    assert_eq!(eval("0.1+0.2"), num(0.1 + 0.2));
    assert_eq!(eval("10/4"), num(2.5));
    assert_eq!(eval("+\"abc\""), text("abc"));
    assert_eq!(eval("--3"), num(3.0));
}

#[test]
fn cross_sheet_reference_resolves() {
    let mut b = ModelBuilder::new();
    let a = b.add_sheet("Main");
    let d = b.add_sheet("Данные 2.1");
    b.set_constant(d, 2, 3, Value::Number(41.0));
    b.set_formula(a, 1, 1, "'Данные 2.1'!B3+1", None).unwrap();
    b.set_formula(a, 1, 2, "'данные 2.1'!B4&\"|\"", None)
        .unwrap();
    b.set_formula(a, 1, 3, "SUM('Данные 2.1'!B:B)", None)
        .unwrap();
    b.set_formula(d, 1, 1, "B3*2", None).unwrap();
    let m = b.build().unwrap();
    assert_eq!(m.sheet_id("MAIN"), Some(a));
    assert_eq!(m.sheet_id("nope"), None);
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(a, 1, 1), num(42.0));
    assert_eq!(ev.value(a, 1, 2), text("|"));
    assert_eq!(ev.value(a, 1, 3), num(41.0));
    assert_eq!(ev.value(d, 1, 1), num(82.0));
}

#[test]
fn memoization_evaluates_each_cell_once() {
    let m = book(&[
        ("A1", "1"),
        ("B1", "=A1+1"),
        ("C1", "=B1+B1+A1"),
        ("D1", "=C1+B1"),
        ("E1", "=SUM(B1:D1)"),
    ]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 5, 1), num(2.0 + 5.0 + 7.0));
    assert_eq!(ev.evaluated_cells(), 4);
    assert_eq!(ev.value(s, 4, 1), num(7.0));
    assert_eq!(ev.value(s, 5, 1), num(14.0));
    assert_eq!(ev.evaluated_cells(), 4);
}

#[test]
fn override_replaces_constant_and_formula() {
    let m = book(&[("A1", "1"), ("B1", "=A1*10"), ("C1", "=B1+1")]);
    let s = m.sheet_id(S).unwrap();
    let mut o = Overrides::new();
    o.insert((s, 1, 1), num(5.0));
    let mut ev = m.evaluator(o);
    assert_eq!(ev.value(s, 3, 1), num(51.0));
    let o = Overrides::from_iter([((s, 2, 1), num(7.0))]);
    let mut ev = m.evaluator(o);
    assert_eq!(ev.value(s, 2, 1), num(7.0));
    assert_eq!(ev.value(s, 3, 1), num(8.0));
    // override of a cell without content, read through a range
    let m = book(&[("B1", "=SUM(A1:A3)")]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::from_iter([((s, 1, 2), num(9.0))]));
    assert_eq!(ev.value(s, 2, 1), num(9.0));
    // untouched model is unaffected
    assert_eq!(m.evaluator(Overrides::new()).value(s, 2, 1), num(0.0));
}

#[test]
fn model_api_reports_cells_and_cached_values() {
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("S");
    b.set_constant(s, 1, 1, num(1.0));
    b.set_formula(s, 3, 7, "A1", Some(num(1.0))).unwrap();
    b.set_formula(s, 2, 2, "A1", None).unwrap();
    let m = b.build().unwrap();
    assert_eq!(m.used_range(s), (3, 7));
    let mut f: Vec<_> = m.formula_cells().collect();
    f.sort_unstable_by_key(|&(_, c, r)| (c, r));
    assert_eq!(f, vec![(s, 2, 2), (s, 3, 7)]);
    assert_eq!(m.cached(s, 3, 7), Some(&num(1.0)));
    assert_eq!(m.cached(s, 2, 2), None);
    assert_eq!(m.cached(s, 9, 9), None);
}

#[test]
fn deep_chain_of_100000_cells_does_not_overflow_the_stack() {
    let h = thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let n = 100_000u32;
            let mut b = ModelBuilder::new();
            let s = b.add_sheet("S");
            b.set_constant(s, 1, 1, num(1.0));
            for r in 2..=n {
                b.set_formula(s, 1, r, &format!("A{}+1", r - 1), None)
                    .unwrap();
            }
            let m = b.build().unwrap();
            let mut ev = m.evaluator(Overrides::new());
            assert_eq!(ev.value(s, 1, n), num(f64::from(n)));
            assert_eq!(ev.evaluated_cells(), (n - 1) as usize);
            drop(ev);
            drop(m);
        })
        .unwrap();
    h.join().unwrap();
}

#[test]
fn deep_chain_through_ranges_and_if_does_not_overflow_the_stack() {
    let h = thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let n = 20_000u32;
            let mut b = ModelBuilder::new();
            let s = b.add_sheet("S");
            b.set_constant(s, 1, 1, num(1.0));
            for r in 2..=n {
                let f = format!("IF(A{p}>0,SUM(A{p}:A{p})+1,0)", p = r - 1);
                b.set_formula(s, 1, r, &f, None).unwrap();
            }
            let m = b.build().unwrap();
            let mut ev = m.evaluator(Overrides::new());
            assert_eq!(ev.value(s, 1, n), num(f64::from(n)));
        })
        .unwrap();
    h.join().unwrap();
}

#[test]
fn long_flat_expression_evaluates() {
    let h = thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            // The parser caps formulas at 8192 characters: 4000 literal terms
            // or 2700 reference terms are the longest flat chains possible.
            let lits = vec!["1"; 4000].join("+");
            let f = vec!["A1"; 2700].join("+");
            let mut b = ModelBuilder::new();
            let s = b.add_sheet("S");
            b.set_constant(s, 1, 1, num(2.0));
            b.set_formula(s, 2, 1, &f, None).unwrap();
            b.set_formula(s, 3, 1, &lits, None).unwrap();
            let m = b.build().unwrap();
            let (c, r) = parse_a1("B1").unwrap();
            let mut ev = m.evaluator(Overrides::new());
            assert_eq!(ev.value(s, c, r), num(5400.0));
            assert_eq!(ev.value(s, 3, 1), num(4000.0));
        })
        .unwrap();
    h.join().unwrap();
}
