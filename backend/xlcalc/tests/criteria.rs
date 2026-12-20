#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;
use common::*;
use xlcalc::{ExcelError, ModelBuilder, Overrides, Value};

const D: [(&str, &str); 12] = [
    ("A1", "apple"),
    ("B1", "1"),
    ("A2", "Apricot"),
    ("B2", "2"),
    ("A3", "banana"),
    ("B3", "4"),
    ("A4", "5"),
    ("B4", "8"),
    ("A5", "'5"),
    ("B5", "16"),
    ("A6", "Нефть"),
    ("B6", "32"),
];

fn sumif(crit: &str) -> Value {
    eval_in(&D, &format!("SUMIF(A1:A6,{crit},B1:B6)"))
}

#[test]
fn sumif_equality_and_operator_criteria() {
    let n = [
        ("A1", "1"),
        ("A2", "5"),
        ("A3", "10"),
        ("A4", "x"),
        ("B1", "100"),
        ("B2", "200"),
        ("B3", "400"),
        ("B4", "800"),
    ];
    let f = |c: &str| eval_in(&n, &format!("SUMIF(A1:A4,{c},B1:B4)"));
    assert_eq!(f("5"), num(200.0));
    assert_eq!(f("\">=5\""), num(600.0));
    assert_eq!(f("\">5\""), num(400.0));
    assert_eq!(f("\"<5\""), num(100.0));
    assert_eq!(f("\"<=5\""), num(300.0));
    assert_eq!(f("\"<>5\""), num(1300.0));
    assert_eq!(f("\"=5\""), num(200.0));
    assert_eq!(f("\"X\""), num(800.0));
    assert_eq!(f("\"<>x\""), num(700.0));
    // without sum_range the criteria range is summed
    assert_eq!(eval_in(&n, "SUMIF(A1:A4,\">=5\")"), num(15.0));
}

#[test]
fn sumifs_requires_same_shape_ranges() {
    assert_eq!(
        eval_in(&D, "SUMIFS(B1:B6,A1:A5,\"apple\")"),
        err(ExcelError::Value)
    );
    assert_eq!(
        eval_in(&D, "SUMIFS(B1:B6,A1:A6,\"apple\",B1:B5,1)"),
        err(ExcelError::Value)
    );
    assert_eq!(eval_in(&D, "SUMIFS(B1:B6,A1:A6,\"apple\")"), num(1.0));
    // all pairs must match (AND)
    assert_eq!(
        eval_in(&D, "SUMIFS(B1:B6,A1:A6,\"ap*\",B1:B6,\">1\")"),
        num(2.0)
    );
}

#[test]
fn sumifs_with_whole_column_ranges_is_bounded_by_used_range() {
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("Data");
    let t = b.add_sheet("Out");
    for r in 1..=50u32 {
        b.set_constant(s, 6, r, Value::Number(f64::from(r)));
        b.set_constant(
            s,
            7,
            r,
            Value::Text(if r % 2 == 0 { "even" } else { "odd" }.into()),
        );
    }
    b.set_formula(t, 1, 1, "SUMIFS(Data!F:F,Data!G:G,\"even\")", None)
        .unwrap();
    b.set_formula(t, 1, 2, "SUMIF(Data!G:G,\"odd\",Data!F:F)", None)
        .unwrap();
    b.set_formula(t, 1, 3, "SUMIF(Data!F:F,\">45\")", None)
        .unwrap();
    let m = b.build().unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(t, 1, 1), num(650.0));
    assert_eq!(ev.value(t, 1, 2), num(625.0));
    assert_eq!(ev.value(t, 1, 3), num(46.0 + 47.0 + 48.0 + 49.0 + 50.0));
    // an override far below the used range is still seen
    let mut ov = Overrides::new();
    ov.insert((s, 6, 900), Value::Number(1000.0));
    ov.insert((s, 7, 900), Value::Text("even".into()));
    let mut ev = m.evaluator(ov);
    assert_eq!(ev.value(t, 1, 1), num(1650.0));
}

#[test]
fn criteria_wildcards_star_and_question_mark() {
    assert_eq!(sumif("\"ap*\""), num(3.0));
    assert_eq!(sumif("\"a?ple\""), num(1.0));
    assert_eq!(sumif("\"*an*\""), num(4.0));
    assert_eq!(sumif("\"?????\""), num(1.0 + 32.0));
    assert_eq!(sumif("\"нефт?\""), num(32.0));
    assert_eq!(sumif("\"*\""), num(1.0 + 2.0 + 4.0 + 16.0 + 32.0));
    let cells = [("A1", "a*b"), ("B1", "5"), ("A2", "axb"), ("B2", "7")];
    assert_eq!(eval_in(&cells, "SUMIF(A1:A2,\"a~*b\",B1:B2)"), num(5.0));
    assert_eq!(eval_in(&cells, "SUMIF(A1:A2,\"a*b\",B1:B2)"), num(12.0));
}

#[test]
fn sumifs_numeric_text_criterion_matches_both_types() {
    // numeric 5 (B 8) and text "5" (B 16)
    assert_eq!(sumif("\"5\""), num(24.0));
    assert_eq!(sumif("5"), num(24.0));
    assert_eq!(eval_in(&D, "SUMIFS(B1:B6,A1:A6,\"5\")"), num(24.0));
    assert_eq!(sumif("\">4\""), num(8.0), "operators compare numbers only");
}

#[test]
fn sumifs_ignores_text_in_sum_range() {
    let cells = [
        ("A1", "k"),
        ("A2", "k"),
        ("A3", "k"),
        ("A4", "k"),
        ("B1", "3"),
        ("B2", "x"),
        ("B3", "TRUE"),
        ("B4", "4"),
    ];
    assert_eq!(eval_in(&cells, "SUMIFS(B1:B5,A1:A5,\"k\")"), num(7.0));
    // an error in a summed cell is returned; in an unmatched row it is not
    let e = [("A1", "k"), ("A2", "j"), ("B1", "#N/A"), ("B2", "1")];
    assert_eq!(
        eval_in(&e, "SUMIFS(B1:B2,A1:A2,\"k\")"),
        err(ExcelError::Na)
    );
    assert_eq!(eval_in(&e, "SUMIFS(B1:B2,A1:A2,\"j\")"), num(1.0));
    // an error in the criteria range never matches
    let c = [("A1", "#N/A"), ("A2", "j"), ("B1", "5"), ("B2", "1")];
    assert_eq!(eval_in(&c, "SUMIFS(B1:B2,A1:A2,\"<>j\")"), num(0.0));
    assert_eq!(eval_in(&c, "SUMIFS(B1:B2,A1:A2,\"j\")"), num(1.0));
}

#[test]
fn criteria_operators_on_text_and_numbers() {
    assert_eq!(sumif("\"<>apple\""), num(2.0 + 4.0 + 8.0 + 16.0 + 32.0));
    assert_eq!(
        sumif("\">b\""),
        num(4.0 + 32.0),
        "text compare, text cells only"
    );
    assert_eq!(
        sumif("\"<=apple\""),
        num(1.0 + 16.0),
        "text \"5\" sorts before letters"
    );
    assert_eq!(sumif("\"=apple\""), num(1.0));
    assert_eq!(sumif("\"<>ap*\""), num(4.0 + 8.0 + 16.0 + 32.0));
    // criterion from a cell reference
    let mut c = D.to_vec();
    c.push(("D1", ">=4"));
    c.push(("D2", "5"));
    c.push(("D3", "APPLE"));
    assert_eq!(eval_in(&c, "SUMIF(B1:B6,D1)"), num(4.0 + 8.0 + 16.0 + 32.0));
    assert_eq!(eval_in(&c, "SUMIF(A1:A6,D2,B1:B6)"), num(24.0));
    assert_eq!(eval_in(&c, "SUMIF(A1:A6,D3,B1:B6)"), num(1.0));
    // empty-string criterion matches empty and empty-text cells
    let e = [
        ("A1", "x"),
        ("A3", "'"),
        ("B1", "1"),
        ("B2", "2"),
        ("B3", "4"),
    ];
    assert_eq!(eval_in(&e, "SUMIF(A1:A3,\"\",B1:B3)"), num(6.0));
    assert_eq!(eval_in(&e, "SUMIF(A1:A3,\"<>\",B1:B3)"), num(1.0));
    // error value as criterion matches that error
    let x = [("A1", "#N/A"), ("A2", "#DIV/0!"), ("B1", "1"), ("B2", "2")];
    assert_eq!(eval_in(&x, "SUMIF(A1:A2,#N/A,B1:B2)"), num(1.0));
}

#[test]
fn whole_column_ranges_compare_by_declared_size_across_sheets() {
    let mut b = ModelBuilder::new();
    let data = b.add_sheet("Data");
    let other = b.add_sheet("Other");
    let t = b.add_sheet("Out");
    for r in 1..=50u32 {
        b.set_constant(data, 6, r, Value::Number(f64::from(r)));
    }
    for r in 1..=30u32 {
        b.set_constant(other, 7, r, Value::Text("x".into()));
    }
    // both are 1,048,576 rows tall in Excel, whatever the used extents
    b.set_formula(t, 1, 1, "SUMIFS(Data!F:F,Other!G:G,\"x\")", None)
        .unwrap();
    b.set_formula(t, 1, 2, "SUMIF(Other!G:G,\"x\",Data!F:F)", None)
        .unwrap();
    b.set_formula(t, 1, 3, "SUMPRODUCT(Data!F:F,Other!G:G)", None)
        .unwrap();
    // a whole column is not the same shape as a bounded range
    b.set_formula(t, 1, 4, "SUMIFS(Data!F:F,Data!G1:G100,\"x\")", None)
        .unwrap();
    let m = b.build().unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(t, 1, 1), num((1..=30).sum::<u32>().into()));
    assert_eq!(ev.value(t, 1, 2), num((1..=30).sum::<u32>().into()));
    assert_eq!(ev.value(t, 1, 3), num(0.0));
    assert_eq!(ev.value(t, 1, 4), err(ExcelError::Value));
}

#[test]
fn sumif_short_sum_range_is_resized_to_the_criteria_range() {
    // Excel reads B1:B6 (same size as A1:A6, from B1), so B4:B6 count.
    assert_eq!(
        eval_in(&D, "SUMIF(A1:A6,\"*\",B1:B3)"),
        num(1.0 + 2.0 + 4.0 + 16.0 + 32.0)
    );
    assert_eq!(eval_in(&D, "SUMIF(A1:A6,\"ap*\",B1:B1)"), num(3.0));
    // the resize starts at the top-left cell of sum_range
    assert_eq!(eval_in(&D, "SUMIF(A1:A2,\"*\",B2:B3)"), num(6.0));
}

#[test]
fn logical_functions_coerce_only_literal_true_false_text() {
    assert_eq!(eval_in(&[], "IF(\"TRUE\",1,2)"), num(1.0));
    assert_eq!(eval_in(&[], "IF(\"false\",1,2)"), num(2.0));
    assert_eq!(eval_in(&[], "IF(\"x\",1,2)"), err(ExcelError::Value));
    assert_eq!(eval_in(&[], "AND(\"TRUE\",1)"), Value::Bool(true));
    assert_eq!(eval_in(&[], "OR(\"FALSE\",0)"), Value::Bool(false));
    assert_eq!(eval_in(&[], "AND(\"x\",1)"), err(ExcelError::Value));
    // text that sits in a cell is not coerced
    let c = [("A1", "'TRUE")];
    assert_eq!(eval_in(&c, "IF(A1,1,2)"), err(ExcelError::Value));
}

#[test]
fn text_criteria_literals_and_empty_operands() {
    let d = [
        ("A1", "TRUE"),
        ("A2", "x"),
        ("A3", "#N/A"),
        ("B1", "1"),
        ("B2", "2"),
        ("B3", "4"),
    ];
    let f = |c: &str| eval_in(&d, &format!("SUMIF(A1:A3,{c},B1:B3)"));
    assert_eq!(f("\"=#N/A\""), num(4.0));
    assert_eq!(f("\"<>\""), num(3.0));
    assert_eq!(f("\"=\""), num(0.0));
    // an order operator keeps a literal-looking word as plain text
    assert_eq!(f("\">x\""), num(0.0));
    assert_eq!(f("\"<>TRUE\""), num(3.0));
}
