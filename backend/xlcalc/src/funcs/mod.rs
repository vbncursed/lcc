//! Worksheet function dispatch.

use crate::ast::{ExcelError, Func};
use crate::coerce::to_number;
use crate::compile::Rect;
use crate::eval::{Evaluator, Item};
use crate::value::Value;

pub(crate) mod criteria;
pub(crate) mod grid;
pub(crate) mod logic;
pub(crate) mod lookup;
pub(crate) mod math;
pub(crate) mod sumproduct;
pub(crate) mod text;
pub(crate) mod wildcard;

/// Feeds `f` every non-empty cell of `r` in order, stopping at the first
/// error cell, which is returned.
pub(crate) fn visit_until_error(
    ev: &Evaluator<'_>,
    r: Rect,
    mut f: impl FnMut(&Value),
) -> Result<(), ExcelError> {
    let mut bad = None;
    // `r` came off the operand stack, so it is already bounded by the used range.
    ev.visit_range(&r, |_, _, v| {
        match v {
            Value::Error(e) => bad = Some(*e),
            v => f(v),
        }
        bad.is_none()
    });
    bad.map_or(Ok(()), Err)
}

type Handler = fn(&[Item], &Evaluator<'_>) -> Value;

/// Implementation of each function that is evaluated on operands.
const HANDLERS: [(Func, Handler); 14] = [
    (Func::Sum, math::sum),
    (Func::Average, math::average),
    (Func::Abs, math::abs),
    (Func::Round, |a, ev| math::round(a, ev, false)),
    (Func::RoundUp, |a, ev| math::round(a, ev, true)),
    (Func::And, |a, ev| logic::logical(a, ev, true)),
    (Func::Or, |a, ev| logic::logical(a, ev, false)),
    (Func::Concatenate, text::concatenate),
    (Func::Right, text::right),
    (Func::VLookup, lookup::vlookup),
    (Func::HLookup, lookup::hlookup),
    (Func::SumIf, criteria::sumif),
    (Func::SumIfs, criteria::sumifs),
    (Func::SumProduct, sumproduct::sumproduct),
];

/// Calls `func` on already evaluated operands. `IF` never gets here: it is
/// compiled into jumps.
pub(crate) fn call(func: Func, args: &[Item], ev: &Evaluator<'_>) -> Value {
    HANDLERS
        .iter()
        .find(|(f, _)| *f == func)
        .map_or(Value::Error(ExcelError::Value), |(_, h)| h(args, ev))
}

/// Operand `i` as a number (`Err` carries the error value to return).
pub(crate) fn number_arg(args: &[Item], i: usize, ev: &Evaluator<'_>) -> Result<f64, ExcelError> {
    match args.get(i) {
        Some(a) => to_number(&ev.scalar(a)),
        None => Err(ExcelError::Value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every function but `IF` (compiled into jumps) has exactly one handler.
    #[test]
    fn every_function_but_if_has_exactly_one_handler() {
        let mut seen = [0_u8; crate::tests::FUNC_COUNT];
        for (f, _) in HANDLERS {
            seen[crate::tests::func_ordinal(f)] += 1;
        }
        seen[crate::tests::func_ordinal(Func::If)] += 1;
        assert_eq!(seen, [1; crate::tests::FUNC_COUNT]);
    }
}
