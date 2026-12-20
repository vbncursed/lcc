#![allow(dead_code, clippy::unwrap_used, clippy::many_single_char_names)]

use xlcalc::addr::parse_a1;
use xlcalc::{ExcelError, Model, ModelBuilder, Overrides, SheetId, Value};

pub const S: &str = "S";

/// Parses a cell source: `=...` formula, `'text`, `TRUE`/`FALSE`, a number,
/// `#DIV/0!`-style error literal; anything else is text.
pub fn put(b: &mut ModelBuilder, sheet: SheetId, addr: &str, src: &str) {
    let (c, r) = parse_a1(addr).unwrap();
    if let Some(f) = src.strip_prefix('=') {
        b.set_formula(sheet, c, r, f, None).unwrap();
    } else {
        let v = if let Some(t) = src.strip_prefix('\'') {
            Value::Text(t.to_string())
        } else if src == "TRUE" || src == "FALSE" {
            Value::Bool(src == "TRUE")
        } else if let Ok(n) = src.parse::<f64>() {
            Value::Number(n)
        } else if let Some(e) = ExcelError::from_str(src) {
            Value::Error(e)
        } else {
            Value::Text(src.to_string())
        };
        b.set_constant(sheet, c, r, v);
    }
}

pub fn book(cells: &[(&str, &str)]) -> Model {
    let mut b = ModelBuilder::new();
    let s = b.add_sheet(S);
    for (a, src) in cells {
        put(&mut b, s, a, src);
    }
    b.build().unwrap()
}

/// Evaluates `formula` placed at Z99 of a sheet holding `cells`.
pub fn eval_in(cells: &[(&str, &str)], formula: &str) -> Value {
    let mut all = cells.to_vec();
    let f = format!("={formula}");
    all.push(("Z99", &f));
    let m = book(&all);
    let s = m.sheet_id(S).unwrap();
    let (c, r) = parse_a1("Z99").unwrap();
    m.evaluator(Overrides::new()).value(s, c, r)
}

pub fn eval(formula: &str) -> Value {
    eval_in(&[], formula)
}

pub fn num(n: f64) -> Value {
    Value::Number(n)
}

pub fn text(s: &str) -> Value {
    Value::Text(s.to_string())
}

pub fn err(e: ExcelError) -> Value {
    Value::Error(e)
}
