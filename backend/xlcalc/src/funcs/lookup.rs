//! `VLOOKUP` / `HLOOKUP`, exact match only.
//!
//! The 4th argument must be `0`/`FALSE` (literals are checked when the model
//! is built; computed values when the formula runs). Lookups use a hash index
//! of the key line (see `crate::index`), except text lookup values containing
//! `*`, `?` or `~`, which scan the key line for the first wildcard match.

use super::wildcard::{Wildcard, has_wildcard};
use crate::ast::ExcelError;
use crate::coerce::to_number;
use crate::eval::RangeView;
use crate::eval::{Evaluator, Item};
use crate::index::Key;
use crate::value::Value;

pub(crate) fn vlookup(args: &[Item], ev: &Evaluator<'_>) -> Value {
    lookup(args, ev, true)
}

pub(crate) fn hlookup(args: &[Item], ev: &Evaluator<'_>) -> Value {
    lookup(args, ev, false)
}

fn fail(e: ExcelError) -> Value {
    Value::Error(e)
}

/// Position of the (1-based, along the key line) first matching key.
fn find(needle: &Value, table: &RangeView, vertical: bool, ev: &Evaluator<'_>) -> Option<u32> {
    if let Value::Text(s) = needle
        && has_wildcard(s)
    {
        let pat = Wildcard::new(s);
        let len = if vertical {
            table.height()
        } else {
            table.width()
        };
        return (1..=len).find(|&k| {
            let (c, r) = if vertical { (1, k) } else { (k, 1) };
            matches!(table.get_ref(ev, c, r), Value::Text(t) if pat.is_match(t))
        });
    }
    let key = Key::of(needle)?;
    ev.lookup_index(table, vertical).find(&key)
}

/// Exact-match flag (4th argument): false/0/blank is accepted; an absent flag or anything
/// else (approximate match) is `#VALUE!`; an error operand is returned as is.
fn check_exact_flag(args: &[Item], ev: &Evaluator<'_>) -> Result<(), ExcelError> {
    match args.get(3).map(|m| ev.scalar(m)) {
        Some(Value::Number(0.0) | Value::Bool(false) | Value::Empty) => Ok(()),
        Some(Value::Error(e)) => Err(e),
        _ => Err(ExcelError::Value),
    }
}

/// The 1-based column/row index operand, truncated toward zero like Excel.
fn index_arg(index: &Item, ev: &Evaluator<'_>) -> Result<f64, ExcelError> {
    match to_number(&ev.scalar(index)) {
        Ok(n) if n.trunc() >= 1.0 => Ok(n.trunc()),
        Ok(_) => Err(ExcelError::Value),
        Err(e) => Err(e),
    }
}

fn lookup(args: &[Item], ev: &Evaluator<'_>, vertical: bool) -> Value {
    lookup_value(args, ev, vertical).unwrap_or_else(fail)
}

fn lookup_value(args: &[Item], ev: &Evaluator<'_>, vertical: bool) -> Result<Value, ExcelError> {
    let (Some(needle), Some(Item::Range(rect)), Some(index)) =
        (args.first(), args.get(1), args.get(2))
    else {
        return Err(ExcelError::Value);
    };
    check_exact_flag(args, ev)?;
    let needle = ev.scalar(needle);
    if let Value::Error(e) = needle {
        return Err(e);
    }
    let n = index_arg(index, ev)?;
    let table = RangeView::new(rect);
    let span = if vertical {
        table.width()
    } else {
        table.height()
    };
    if n > f64::from(span) {
        return Err(ExcelError::Ref);
    }
    // n is whole (truncated), in 1..=span (checked above), so it fits u32.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = n as u32;
    let pos = find(&needle, &table, vertical, ev).ok_or(ExcelError::Na)?;
    let (c, r) = if vertical { (n, pos) } else { (pos, n) };
    // A blank target stays blank inside expressions (`&""`, `=""`); the
    // cell-level rule turns a whole-formula blank into 0.
    Ok(table.get_ref(ev, c, r).clone())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // why: test setup; a panic is the failure report
mod tests {
    use super::*;
    use crate::{Overrides, model::ModelBuilder};

    fn flag(args: &[Item]) -> Result<(), ExcelError> {
        let model = ModelBuilder::new().build().unwrap();
        check_exact_flag(args, &model.evaluator(Overrides::new()))
    }

    #[test]
    fn only_an_explicit_exact_flag_is_accepted() {
        let with = |v: Value| {
            [
                Item::V(Value::Empty),
                Item::V(Value::Empty),
                Item::V(Value::Empty),
                Item::V(v),
            ]
        };
        assert_eq!(
            flag(&[]),
            Err(ExcelError::Value),
            "absent flag means approximate in Excel"
        );
        assert_eq!(flag(&with(Value::Number(0.0))), Ok(()));
        assert_eq!(flag(&with(Value::Bool(false))), Ok(()));
        assert_eq!(flag(&with(Value::Empty)), Ok(()));
        assert_eq!(flag(&with(Value::Bool(true))), Err(ExcelError::Value));
        assert_eq!(
            flag(&with(Value::Error(ExcelError::Na))),
            Err(ExcelError::Na)
        );
    }
}
