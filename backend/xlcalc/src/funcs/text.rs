//! `CONCATENATE` / `RIGHT`.

use super::number_arg;
use crate::ast::ExcelError;
use crate::eval::{Evaluator, Item};
use crate::value::Value;

/// Coerces every argument with [`Value::to_excel_text`]; an error argument or
/// a multi-cell range is returned as the error.
pub(crate) fn concatenate(args: &[Item], ev: &Evaluator<'_>) -> Value {
    let mut out = String::new();
    for a in args {
        match ev.scalar(a) {
            Value::Error(e) => return Value::Error(e),
            v => out.push_str(&v.to_excel_text()),
        }
    }
    Value::Text(out)
}

/// `RIGHT(text, [n])`: the last `n` (default 1, truncated) characters.
pub(crate) fn right(args: &[Item], ev: &Evaluator<'_>) -> Value {
    let Some(first) = args.first() else {
        return Value::Error(ExcelError::Value);
    };
    let text = match ev.scalar(first) {
        Value::Error(e) => return Value::Error(e),
        v => v.to_excel_text(),
    };
    let n = if args.len() > 1 {
        match number_arg(args, 1, ev) {
            Ok(n) => n.trunc(),
            Err(e) => return Value::Error(e),
        }
    } else {
        1.0
    };
    if n < 0.0 {
        return Value::Error(ExcelError::Value);
    }
    let total = text.chars().count();
    // n >= 0 here (negatives rejected above) and < 4e9 on the cast branch, which fits usize.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let want = if n >= 4e9 { usize::MAX } else { n as usize };
    Value::Text(text.chars().skip(total - want.min(total)).collect())
}
