//! `SUMIF` / `SUMIFS` and the criteria they share.
//!
//! Excel rules implemented here (the oracle comparison will confirm them):
//! * a number, or text that reads as a number (`"5"`, `">=5"`), compares
//!   numerically: with `=`/`<>` it also reaches text cells that read as that
//!   number (`"5"` matches both `5` and `"5"`), with `<`, `>`, ... only
//!   numeric cells;
//! * other text compares case-insensitively; `=`/`<>` (or no operator) use
//!   wildcards `*` `?` with `~` as escape, and only text cells can match a
//!   text pattern; `<`, `>`, ... order text cells;
//! * `""`/`"="` match empty and empty-text cells, `"<>"` everything else;
//! * `TRUE`/`FALSE` match booleans, an error literal or error value matches
//!   that error; error cells match nothing else (they are ignored);
//! * an empty cell used as criterion means `0`.

use std::cmp::Ordering;

use super::grid::Grid;
use super::wildcard::Wildcard;
use crate::ast::ExcelError;
use crate::coerce::{Cmp, cmp_numbers, finite, lower_chars, parse_numeric_text};
use crate::eval::{Evaluator, Item};
use crate::value::Value;

#[derive(Debug)]
pub(crate) enum Criterion {
    Number {
        cmp: Cmp,
        n: f64,
    },
    Bool(bool),
    Error(ExcelError),
    /// `""` / `"="` (`negate` false) or `"<>"` (`negate` true).
    Blank {
        negate: bool,
    },
    Text {
        cmp: Cmp,
        pat: Wildcard,
        lower: String,
    },
}

fn split_operator(s: &str) -> (Cmp, &str) {
    for (op, cmp) in [
        ("<=", Cmp::Le),
        (">=", Cmp::Ge),
        ("<>", Cmp::Ne),
        ("=", Cmp::Eq),
        ("<", Cmp::Lt),
        (">", Cmp::Gt),
    ] {
        if let Some(rest) = s.strip_prefix(op) {
            return (cmp, rest);
        }
    }
    (Cmp::Eq, s)
}

/// `TRUE`, `FALSE` or an error literal after `=` (or no operator).
fn literal(cmp: Cmp, rest: &str) -> Option<Criterion> {
    if cmp != Cmp::Eq {
        return None;
    }
    if rest.eq_ignore_ascii_case("true") {
        return Some(Criterion::Bool(true));
    }
    if rest.eq_ignore_ascii_case("false") {
        return Some(Criterion::Bool(false));
    }
    ExcelError::from_str(rest).map(Criterion::Error)
}

impl Criterion {
    pub(crate) fn from_value(v: &Value) -> Self {
        match v {
            Value::Number(n) => Self::Number {
                cmp: Cmp::Eq,
                n: *n,
            },
            Value::Empty => Self::Number {
                cmp: Cmp::Eq,
                n: 0.0,
            },
            Value::Bool(b) => Self::Bool(*b),
            Value::Error(e) => Self::Error(*e),
            Value::Text(s) => Self::from_text(s),
        }
    }

    fn from_text(s: &str) -> Self {
        let (cmp, rest) = split_operator(s);
        if rest.is_empty() {
            return Self::empty_operand(cmp);
        }
        if let Some(n) = parse_numeric_text(rest) {
            return Self::Number { cmp, n };
        }
        literal(cmp, rest).unwrap_or_else(|| Self::text(cmp, rest))
    }

    /// `""` after an operator: `=`/`<>` test for blank, the others order text.
    fn empty_operand(cmp: Cmp) -> Self {
        match cmp {
            Cmp::Eq => Self::Blank { negate: false },
            Cmp::Ne => Self::Blank { negate: true },
            _ => Self::text(cmp, ""),
        }
    }

    fn text(cmp: Cmp, operand: &str) -> Self {
        Self::Text {
            cmp,
            pat: Wildcard::new(operand),
            lower: lower_chars(operand).collect(),
        }
    }

    pub(crate) fn matches(&self, cell: &Value) -> bool {
        match self {
            Self::Number { cmp, n } => number_matches(*cmp, *n, cell),
            Self::Bool(b) => matches!(cell, Value::Bool(x) if x == b),
            Self::Error(e) => matches!(cell, Value::Error(x) if x == e),
            Self::Blank { negate } => blank_matches(*negate, cell),
            Self::Text { cmp, pat, lower } => text_matches(*cmp, (pat, lower), cell),
        }
    }
}

/// `=` (or `<>` when `negate`) against an empty criterion: empty cells and
/// empty text are blank, errors never match.
fn blank_matches(negate: bool, cell: &Value) -> bool {
    match cell {
        Value::Error(_) => false,
        Value::Empty => !negate,
        Value::Text(t) => t.is_empty() != negate,
        _ => negate,
    }
}

/// A numeric criterion against a cell; numeric-looking text counts for `=`/`<>`.
fn number_matches(cmp: Cmp, n: f64, cell: &Value) -> bool {
    match cell {
        Value::Number(x) => cmp.test(cmp_numbers(*x, n)),
        Value::Text(t) if matches!(cmp, Cmp::Eq | Cmp::Ne) => {
            let same = parse_numeric_text(t).is_some_and(|x| cmp_numbers(x, n) == Ordering::Equal);
            same == (cmp == Cmp::Eq)
        }
        Value::Empty | Value::Bool(_) => cmp == Cmp::Ne,
        _ => false,
    }
}

/// A text criterion (wildcards for `=`/`<>`, case-folded order otherwise).
fn text_matches(cmp: Cmp, (pat, lower): (&Wildcard, &str), cell: &Value) -> bool {
    match (cmp, cell) {
        (Cmp::Eq, Value::Text(t)) => pat.is_match(t),
        (_, Value::Error(_)) | (Cmp::Eq, _) => false,
        (Cmp::Ne, Value::Text(t)) => !pat.is_match(t),
        (Cmp::Ne, _) => true,
        (c, Value::Text(t)) => c.test(lower_chars(t).cmp(lower.chars())),
        _ => false,
    }
}

/// Criterion operand: a scalar (a 1x1 range counts), never a larger range.
fn criterion_of(item: &Item, ev: &Evaluator<'_>) -> Result<Criterion, ExcelError> {
    match ev.scalar(item) {
        Value::Error(ExcelError::Value) if matches!(item, Item::Range(_)) => Err(ExcelError::Value),
        v => Ok(Criterion::from_value(&v)),
    }
}

/// Adds the numeric cell to the sum; an error cell aborts with that error.
fn add(acc: &mut f64, cell: &Value) -> Result<(), ExcelError> {
    match cell {
        Value::Number(n) => *acc += n,
        Value::Error(e) => return Err(*e),
        _ => {}
    }
    Ok(())
}

/// Sums `sum` over the `w` x `h` cells where every condition holds.
fn sum_where(
    sum: &Grid,
    conds: &[(&Grid, &Criterion)],
    (w, h): (u32, u32),
    ev: &Evaluator<'_>,
) -> Value {
    let mut acc = 0.0;
    for j in 0..h {
        for i in 0..w {
            if conds.iter().all(|(g, c)| c.matches(g.get(ev, i, j)))
                && let Err(e) = add(&mut acc, sum.get(ev, i, j))
            {
                return Value::Error(e);
            }
        }
    }
    finite(acc)
}

pub(crate) fn sumif(args: &[Item], ev: &Evaluator<'_>) -> Value {
    let (Some(range), Some(crit)) = (args.first(), args.get(1)) else {
        return Value::Error(ExcelError::Value);
    };
    let range = Grid::new(range);
    let sum = args.get(2).map(Grid::new);
    let crit = match criterion_of(crit, ev) {
        Ok(c) => c,
        Err(e) => return Value::Error(e),
    };
    // Excel reads a range shaped like `range` from the top-left of sum_range.
    let sum = sum.map(|s| s.resized_to(&range));
    let sum_ref = sum.as_ref().unwrap_or(&range);
    sum_where(sum_ref, &[(&range, &crit)], (range.w, range.h), ev)
}

pub(crate) fn sumifs(args: &[Item], ev: &Evaluator<'_>) -> Value {
    let [first, rest @ ..] = args else {
        return Value::Error(ExcelError::Value);
    };
    if rest.len() < 2 || !rest.len().is_multiple_of(2) {
        return Value::Error(ExcelError::Value);
    }
    let sum = Grid::new(first);
    let mut conds = Vec::with_capacity(rest.len() / 2);
    for [range, crit] in rest.as_chunks::<2>().0 {
        let g = Grid::new(range);
        if !g.same_shape(&sum) {
            return Value::Error(ExcelError::Value);
        }
        match criterion_of(crit, ev) {
            Ok(c) => conds.push((g, c)),
            Err(e) => return Value::Error(e),
        }
    }
    let w = conds.iter().map(|(g, _)| g.w).fold(sum.w, u32::max);
    let h = conds.iter().map(|(g, _)| g.h).fold(sum.h, u32::max);
    let refs: Vec<(&Grid, &Criterion)> = conds.iter().map(|(g, c)| (g, c)).collect();
    sum_where(&sum, &refs, (w, h), ev)
}
