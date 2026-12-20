//! `SUM`, `AVERAGE`, `ABS`, `ROUND`, `ROUNDUP`.

use super::{number_arg, visit_until_error};
use crate::ast::ExcelError;
use crate::coerce::{finite, to_number};
use crate::eval::{Evaluator, Item};
use crate::value::{Value, digits15};

/// Feeds `f` every number SUM/AVERAGE see: direct arguments are coerced
/// (`#VALUE!` for non-numeric text), range cells contribute numbers only.
/// The first error in argument order is returned.
fn for_numbers(
    args: &[Item],
    ev: &Evaluator<'_>,
    mut f: impl FnMut(f64),
) -> Result<(), ExcelError> {
    for a in args {
        match a {
            Item::V(v) => f(to_number(v)?),
            Item::Range(r) => visit_until_error(ev, *r, |v| {
                if let Value::Number(n) = v {
                    f(*n);
                }
            })?,
        }
    }
    Ok(())
}

pub(crate) fn sum(args: &[Item], ev: &Evaluator<'_>) -> Value {
    let mut acc = 0.0;
    match for_numbers(args, ev, |n| acc += n) {
        Ok(()) => finite(acc),
        Err(e) => Value::Error(e),
    }
}

pub(crate) fn average(args: &[Item], ev: &Evaluator<'_>) -> Value {
    let (mut acc, mut count) = (0.0, 0u32);
    let r = for_numbers(args, ev, |n| {
        acc += n;
        count += 1;
    });
    match r {
        Err(e) => Value::Error(e),
        Ok(()) if count == 0 => Value::Error(ExcelError::DivZero),
        Ok(()) => finite(acc / f64::from(count)),
    }
}

pub(crate) fn abs(args: &[Item], ev: &Evaluator<'_>) -> Value {
    match number_arg(args, 0, ev) {
        Ok(n) => Value::Number(n.abs()),
        Err(e) => Value::Error(e),
    }
}

/// `ROUND` (half away from zero) / `ROUNDUP` (away from zero) with a possibly
/// negative digit count (truncated toward zero).
pub(crate) fn round(args: &[Item], ev: &Evaluator<'_>, always_up: bool) -> Value {
    let (x, n) = match (number_arg(args, 0, ev), number_arg(args, 1, ev)) {
        (Err(e), _) | (_, Err(e)) => return Value::Error(e),
        (Ok(x), Ok(n)) => (x, n),
    };
    // Clamped to ±1000 first, so the i32 cast cannot truncate.
    #[allow(clippy::cast_possible_truncation)]
    let n = n.trunc().clamp(-1000.0, 1000.0) as i32;
    finite(round_decimal(x, n, always_up))
}

/// Rounds on the 15-significant-digit decimal form of `x`, as Excel does
/// (`ROUND(2.675, 2)` is `2.68` although the binary value is below).
fn round_decimal(value: f64, places: i32, always_up: bool) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let (digits, exp) = digits15(value);
    let keep = i64::from(exp) + 1 + i64::from(places);
    if keep >= 15 {
        return value;
    }
    let len = i64::try_from(digits.len()).unwrap_or(15);
    let sign = if value < 0.0 { "-" } else { "" };
    if keep >= len {
        // Nothing to drop; renormalise to the 15-digit value.
        let text = String::from_utf8_lossy(&digits);
        return format!("{sign}{}.{}e{exp}", &text[..1], &text[1..])
            .parse()
            .unwrap_or(value);
    }
    let kept = kept_digits(&digits, keep, always_up);
    if kept.is_empty() {
        return 0.0;
    }
    let text = String::from_utf8_lossy(&kept);
    format!("{sign}{text}e{}", -places).parse().unwrap_or(value)
}

/// The first `keep` digits (none when negative), rounded up when the first
/// dropped one is 5 or more, or always with `always_up`.
fn kept_digits(digits: &[u8], keep: i64, always_up: bool) -> Vec<u8> {
    let kept_len = usize::try_from(keep.max(0)).unwrap_or(0);
    let mut kept: Vec<u8> = digits[..kept_len.min(digits.len())].to_vec();
    if always_up || (keep >= 0 && digits[kept_len] >= b'5') {
        increment(&mut kept);
    }
    kept
}

/// Adds one unit to a decimal digit string (empty counts as zero).
fn increment(d: &mut Vec<u8>) {
    for b in d.iter_mut().rev() {
        if *b == b'9' {
            *b = b'0';
        } else {
            *b += 1;
            return;
        }
    }
    d.insert(0, b'1');
}
