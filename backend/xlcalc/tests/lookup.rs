#![allow(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    clippy::unreadable_literal
)]

mod common;
use common::*;
use std::time::Instant;
use xlcalc::{ExcelError, ModelBuilder, ModelError, Overrides, Value};

const T: [(&str, &str); 6] = [
    ("A1", "Нефть"),
    ("B1", "10"),
    ("A2", "Газ"),
    ("B2", "20"),
    ("A3", "40"),
    ("B3", "30"),
];

#[test]
fn vlookup_finds_text_key_case_insensitively() {
    assert_eq!(eval_in(&T, "VLOOKUP(\"НЕФТЬ\",A1:B3,2,0)"), num(10.0));
    assert_eq!(eval_in(&T, "VLOOKUP(\"газ\",A1:B3,2,FALSE)"), num(20.0));
    assert_eq!(
        eval_in(&T, "VLOOKUP(\"Gas\",A1:B3,2,0)"),
        err(ExcelError::Na)
    );
}

#[test]
fn vlookup_number_does_not_match_numeric_text() {
    // A3 holds the number 40 (written bare); A4 holds the text "40".
    let cells = [("A3", "40"), ("B3", "1"), ("A4", "'41"), ("B4", "2")];
    assert_eq!(eval_in(&cells, "VLOOKUP(40,A3:B4,2,0)"), num(1.0));
    assert_eq!(
        eval_in(&cells, "VLOOKUP(\"40\",A3:B4,2,0)"),
        err(ExcelError::Na)
    );
    assert_eq!(
        eval_in(&cells, "VLOOKUP(41,A3:B4,2,0)"),
        err(ExcelError::Na)
    );
    assert_eq!(eval_in(&cells, "VLOOKUP(\"41\",A3:B4,2,0)"), num(2.0));
}

#[test]
fn vlookup_column_beyond_range_is_ref_error() {
    assert_eq!(
        eval_in(&T, "VLOOKUP(\"Газ\",A1:B3,3,0)"),
        err(ExcelError::Ref)
    );
    assert_eq!(
        eval_in(&T, "VLOOKUP(\"Газ\",A1:B3,0,0)"),
        err(ExcelError::Value)
    );
    // Excel truncates the index toward zero: 2.9 is column 2, 0.5 is 0.
    assert_eq!(eval_in(&T, "VLOOKUP(\"Газ\",A1:B3,2.9,0)"), num(20.0));
    assert_eq!(
        eval_in(&T, "VLOOKUP(\"Газ\",A1:B3,0.5,0)"),
        err(ExcelError::Value)
    );
    assert_eq!(
        eval_in(&T, "VLOOKUP(\"Газ\",A1:B3,3.1,0)"),
        err(ExcelError::Ref)
    );
}

#[test]
fn vlookup_not_found_is_na() {
    assert_eq!(
        eval_in(&T, "VLOOKUP(\"нет\",A1:B3,2,0)"),
        err(ExcelError::Na)
    );
    assert_eq!(eval_in(&T, "VLOOKUP(7,A1:B3,2,0)"), err(ExcelError::Na));
}

#[test]
fn vlookup_returns_error_stored_in_found_cell() {
    let cells = [("A1", "k"), ("B1", "#DIV/0!"), ("A2", "j"), ("B2", "5")];
    assert_eq!(
        eval_in(&cells, "VLOOKUP(\"k\",A1:B2,2,0)"),
        err(ExcelError::DivZero)
    );
}

#[test]
fn vlookup_ignores_errors_in_other_rows() {
    let cells = [
        ("A1", "k"),
        ("B1", "#DIV/0!"),
        ("A2", "j"),
        ("B2", "5"),
        ("C1", "=1/0"),
        ("A3", "=1/0"),
        ("B3", "9"),
    ];
    assert_eq!(eval_in(&cells, "VLOOKUP(\"j\",A1:C3,2,0)"), num(5.0));
}

#[test]
fn vlookup_range_lookup_flag_other_than_exact_is_rejected_at_build() {
    for f in [
        "VLOOKUP(1,A1:B2,2,TRUE)",
        "VLOOKUP(1,A1:B2,2,1)",
        "VLOOKUP(1,A1:B2,2)",
        "HLOOKUP(1,A1:B2,2,1)",
        "VLOOKUP(1,A1:B2,2,\"x\")",
    ] {
        let mut b = ModelBuilder::new();
        let s = b.add_sheet("S");
        b.set_formula(s, 5, 5, f, None).unwrap();
        let e = b.build().err().unwrap();
        assert!(matches!(e, ModelError::UnsupportedLookupMode { .. }), "{f}");
    }
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("S");
    b.set_formula(s, 5, 5, "VLOOKUP(1,A1:B2,2,FALSE)", None)
        .unwrap();
    b.set_formula(s, 6, 5, "VLOOKUP(1,A1:B2,2,C1)", None)
        .unwrap();
    assert!(b.build().is_ok());
    // dynamic mode: 0/FALSE/empty exact, anything else #VALUE!
    let cells = [("A1", "1"), ("B1", "7"), ("C1", "1")];
    assert_eq!(
        eval_in(&cells, "VLOOKUP(1,A1:B1,2,C1)"),
        err(ExcelError::Value)
    );
    assert_eq!(eval_in(&cells, "VLOOKUP(1,A1:B1,2,D1)"), num(7.0));
    assert_eq!(eval_in(&cells, "VLOOKUP(1,A1:B1,2,C1-1)"), num(7.0));
}

#[test]
fn vlookup_first_match_wins_with_duplicate_keys() {
    let cells = [("A1", "k"), ("B1", "1"), ("A2", "K"), ("B2", "2")];
    assert_eq!(eval_in(&cells, "VLOOKUP(\"k\",A1:B2,2,0)"), num(1.0));
}

#[test]
fn hlookup_matches_row_orientation() {
    let cells = [
        ("A1", "Нефть"),
        ("B1", "Газ"),
        ("C1", "5"),
        ("A2", "1"),
        ("B2", "2"),
        ("C2", "3"),
        ("A3", "x"),
        ("B3", "y"),
        ("C3", "z"),
    ];
    assert_eq!(eval_in(&cells, "HLOOKUP(\"газ\",A1:C3,2,0)"), num(2.0));
    assert_eq!(eval_in(&cells, "HLOOKUP(5,A1:C3,3,0)"), text("z"));
    assert_eq!(
        eval_in(&cells, "HLOOKUP(\"5\",A1:C3,3,0)"),
        err(ExcelError::Na)
    );
    assert_eq!(
        eval_in(&cells, "HLOOKUP(5,A1:C3,4,0)"),
        err(ExcelError::Ref)
    );
}

/// Column A holds `key1..key<rows>`, B..J numbers `r * c`; column L has
/// `lookups` exact VLOOKUPs of column C, the key of row `i` being `1 + i * 29 % rows`.
fn big_lookup_model(rows: u32, lookups: u32) -> (xlcalc::Model, xlcalc::SheetId) {
    let mut b = ModelBuilder::new();
    let s = b.add_sheet("S");
    for r in 1..=rows {
        b.set_constant(s, 1, r, Value::Text(format!("key{r}")));
        for c in 2..=10 {
            b.set_constant(s, c, r, Value::Number(f64::from(r * c)));
        }
    }
    for i in 0..lookups {
        let k = 1 + (i * 29) % rows;
        let f = format!("VLOOKUP(\"KEY{k}\",$A$1:$J${rows},3,0)");
        b.set_formula(s, 12, i + 1, &f, None).unwrap();
    }
    (b.build().unwrap(), s)
}

#[test]
fn vlookup_on_large_table_uses_index() {
    let (rows, lookups) = (60_000u32, 2_000u32);
    let (m, s) = big_lookup_model(rows, lookups);
    let mut ev = m.evaluator(Overrides::new());
    let t = Instant::now();
    for i in 0..lookups {
        let k = 1 + (i * 29) % rows;
        assert_eq!(ev.value(s, 12, i + 1), num(f64::from(k * 3)));
    }
    let took = t.elapsed();
    assert_eq!(m.shared_index_builds(), 1);
    // A second evaluation reuses the shared index.
    let mut ev2 = m.evaluator(Overrides::new());
    assert_eq!(ev2.value(s, 12, 1), num(3.0));
    assert_eq!(m.shared_index_builds(), 1);
    if !cfg!(debug_assertions) {
        assert!(took.as_secs_f64() < 5.0, "took {took:?}");
    }
}

#[test]
fn vlookup_wildcard_lookup_value_uses_linear_scan() {
    let cells = [
        ("A1", "Нефть сырая"),
        ("B1", "1"),
        ("A2", "Нефть товарная"),
        ("B2", "2"),
        ("A3", "a*c"),
        ("B3", "3"),
        ("A4", "5"),
        ("B4", "4"),
    ];
    assert_eq!(eval_in(&cells, "VLOOKUP(\"нефть*\",A1:B4,2,0)"), num(1.0));
    assert_eq!(
        eval_in(&cells, "VLOOKUP(\"*товарная\",A1:B4,2,0)"),
        num(2.0)
    );
    assert_eq!(
        eval_in(&cells, "VLOOKUP(\"нефть ????я\",A1:B4,2,0)"),
        num(1.0)
    );
    assert_eq!(eval_in(&cells, "VLOOKUP(\"a~*c\",A1:B4,2,0)"), num(3.0));
    assert_eq!(
        eval_in(&cells, "VLOOKUP(\"?\",A1:B4,2,0)"),
        err(ExcelError::Na)
    );
}

#[test]
fn vlookup_key_with_trailing_digits_matches_at_15_digits() {
    let cells = [("A1", "0.035"), ("B1", "7")];
    assert_eq!(
        eval_in(&cells, "VLOOKUP(0.035000000000000003,A1:B1,2,0)"),
        num(7.0)
    );
    let cells = [("A1", "0.035000000000000003"), ("B1", "8")];
    assert_eq!(eval_in(&cells, "VLOOKUP(0.035,A1:B1,2,0)"), num(8.0));
    assert_eq!(
        eval_in(&cells, "VLOOKUP(0.0351,A1:B1,2,0)"),
        err(ExcelError::Na)
    );
    let cells = [("A1", "-0"), ("B1", "9")];
    assert_eq!(eval_in(&cells, "VLOOKUP(0,A1:B1,2,0)"), num(9.0));
}

#[test]
fn vlookup_over_formula_table_uses_per_evaluator_index_and_sees_overrides() {
    let m = book(&[
        ("A1", "a"),
        ("B1", "1"),
        ("A2", "=\"b\""),
        ("B2", "2"),
        ("D1", "=VLOOKUP(\"b\",A1:B2,2,0)"),
        ("D2", "=VLOOKUP(\"zzz\",A1:B2,2,0)"),
    ]);
    let s = m.sheet_id(S).unwrap();
    let mut ov = Overrides::new();
    ov.insert((s, 1, 2), text("zzz"));
    let mut ev = m.evaluator(ov);
    assert_eq!(ev.value(s, 4, 1), err(ExcelError::Na));
    assert_eq!(ev.value(s, 4, 2), num(2.0));
    let mut plain = m.evaluator(Overrides::new());
    assert_eq!(plain.value(s, 4, 1), num(2.0));
    assert_eq!(plain.value(s, 4, 2), err(ExcelError::Na));
    assert_eq!(m.shared_index_builds(), 0);
}

#[test]
fn shared_index_is_not_used_for_ranges_with_formula_cells() {
    let m = book(&[
        ("A1", "a"),
        ("A2", "b"),
        ("B1", "=1+1"),
        ("B2", "5"),
        ("D1", "=VLOOKUP(\"b\",A1:B2,2,0)"),
        ("D2", "=VLOOKUP(\"b\",A1:A2,1,0)"),
    ]);
    let s = m.sheet_id(S).unwrap();
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 4, 1), num(5.0));
    assert_eq!(m.shared_index_builds(), 0, "A1:B2 holds a formula cell");
    assert_eq!(ev.value(s, 4, 2), text("b"));
    assert_eq!(m.shared_index_builds(), 1, "A1:A2 is constant-only");
    assert_eq!(m.shared_index_builds(), 1);
    // an override inside a constant table keeps the shared cache clean
    let mut ov = Overrides::new();
    ov.insert((s, 1, 2), text("q"));
    let mut ev = m.evaluator(ov);
    assert_eq!(ev.value(s, 4, 2), err(ExcelError::Na));
    assert_eq!(m.shared_index_builds(), 1);
    let mut ev = m.evaluator(Overrides::new());
    assert_eq!(ev.value(s, 4, 2), text("b"));
}

#[test]
fn vlookup_lookup_value_error_propagates() {
    let cells = [("A1", "k"), ("B1", "1"), ("C1", "#N/A"), ("C2", "=1/0")];
    assert_eq!(
        eval_in(&cells, "VLOOKUP(C1,A1:B1,2,0)"),
        err(ExcelError::Na)
    );
    assert_eq!(
        eval_in(&cells, "VLOOKUP(C2,A1:B1,2,0)"),
        err(ExcelError::DivZero)
    );
}

#[test]
fn vlookup_mixed_numeric_and_text_keys_in_one_column() {
    let cells = [
        ("A1", "abc"),
        ("B1", "1"),
        ("A2", "12.5"),
        ("B2", "2"),
        ("A3", "'12.5"),
        ("B3", "3"),
        ("A4", "TRUE"),
        ("B4", "4"),
        ("A5", "Ключ"),
        ("B5", "5"),
    ];
    assert_eq!(eval_in(&cells, "VLOOKUP(12.5,A1:B5,2,0)"), num(2.0));
    assert_eq!(eval_in(&cells, "VLOOKUP(\"12.5\",A1:B5,2,0)"), num(3.0));
    assert_eq!(eval_in(&cells, "VLOOKUP(TRUE,A1:B5,2,0)"), num(4.0));
    assert_eq!(eval_in(&cells, "VLOOKUP(\"КЛЮЧ\",A1:B5,2,0)"), num(5.0));
    assert_eq!(eval_in(&cells, "VLOOKUP(1,A1:B5,2,0)"), err(ExcelError::Na));
}

#[test]
fn hlookup_on_formula_row() {
    let cells = [
        ("A1", "=\"x\"&\"y\""),
        ("B1", "=1+1"),
        ("A2", "10"),
        ("B2", "20"),
    ];
    assert_eq!(eval_in(&cells, "HLOOKUP(\"XY\",A1:B2,2,0)"), num(10.0));
    assert_eq!(eval_in(&cells, "HLOOKUP(2,A1:B2,2,0)"), num(20.0));
}

/// `cargo test -p xlcalc --release --test lookup -- --ignored --nocapture`.
#[test]
#[ignore = "timing only"]
fn lookup_benchmark_60000_rows() {
    let lookups = 2_000u32;
    let (m, s) = big_lookup_model(60_000, lookups);
    let mut ev = m.evaluator(Overrides::new());
    let t = Instant::now();
    let _ = ev.value(s, 12, 1);
    let first = t.elapsed();
    let t = Instant::now();
    for i in 1..lookups {
        let _ = ev.value(s, 12, i + 1);
    }
    let rest = t.elapsed();
    println!(
        "first lookup (index build) {first:?}; {} more lookups {rest:?} ({:?} each)",
        lookups - 1,
        rest / (lookups - 1)
    );
}
