//! Excel type coercion and operator semantics.

use std::borrow::Cow;
use std::cmp::Ordering;

use crate::ast::{BinOp, ExcelError};
use crate::value::{Sci15, Value};

/// Number from a value: empty is 0, booleans 1/0, numeric text is parsed.
pub(crate) fn to_number(v: &Value) -> Result<f64, ExcelError> {
    match v {
        Value::Number(n) => Ok(*n),
        Value::Empty => Ok(0.0),
        Value::Bool(b) => Ok(f64::from(u8::from(*b))),
        Value::Text(s) => parse_numeric_text(s).ok_or(ExcelError::Value),
        Value::Error(e) => Err(*e),
    }
}

/// `" 12 "`, `"-1.5e3"`, `"50%"`; never `inf`/`nan`/hex.
pub(crate) fn parse_numeric_text(s: &str) -> Option<f64> {
    let t = s.trim();
    let (body, pct) = t
        .strip_suffix('%')
        .map_or((t, false), |b| (b.trim_end(), true));
    let first = body.bytes().next()?;
    if !(first.is_ascii_digit() || matches!(first, b'.' | b'+' | b'-')) {
        return None;
    }
    if !body
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-' | b'e' | b'E'))
    {
        return None;
    }
    let n: f64 = body.parse().ok()?;
    let n = if pct { n / 100.0 } else { n };
    n.is_finite().then_some(n)
}

/// Condition value of `IF`: booleans and numbers only (empty is FALSE).
pub(crate) fn to_condition(v: &Value) -> Result<bool, ExcelError> {
    match v {
        Value::Bool(b) => Ok(*b),
        Value::Number(n) => Ok(*n != 0.0),
        Value::Empty => Ok(false),
        Value::Text(_) => Err(ExcelError::Value),
        Value::Error(e) => Err(*e),
    }
}

/// A finite number, or `#NUM!` for overflow.
pub(crate) fn finite(n: f64) -> Value {
    if n.is_finite() {
        Value::Number(n)
    } else {
        Value::Error(ExcelError::Num)
    }
}

pub(crate) fn negate(v: &Value) -> Value {
    match to_number(v) {
        Ok(n) => Value::Number(0.0 - n),
        Err(e) => Value::Error(e),
    }
}

pub(crate) fn percent(v: &Value) -> Value {
    match to_number(v) {
        Ok(n) => finite(n / 100.0),
        Err(e) => Value::Error(e),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Cmp {
    /// The comparison operator `op`, if it is one.
    pub(crate) fn of(op: BinOp) -> Option<Self> {
        Some(match op {
            BinOp::Eq => Self::Eq,
            BinOp::Ne => Self::Ne,
            BinOp::Lt => Self::Lt,
            BinOp::Le => Self::Le,
            BinOp::Gt => Self::Gt,
            BinOp::Ge => Self::Ge,
            _ => return None,
        })
    }

    pub(crate) fn test(self, o: Ordering) -> bool {
        match self {
            Self::Eq => o == Ordering::Equal,
            Self::Ne => o != Ordering::Equal,
            Self::Lt => o == Ordering::Less,
            Self::Le => o != Ordering::Greater,
            Self::Gt => o == Ordering::Greater,
            Self::Ge => o != Ordering::Less,
        }
    }
}

/// Binary operator; the leftmost error wins.
pub(crate) fn binary(op: BinOp, a: &Value, b: &Value) -> Value {
    if let Value::Error(e) = a {
        return Value::Error(*e);
    }
    if let Value::Error(e) = b {
        return Value::Error(*e);
    }
    match op {
        BinOp::Concat => Value::Text(a.to_excel_text() + &b.to_excel_text()),
        _ => match Cmp::of(op) {
            Some(cmp) => Value::Bool(cmp.test(compare(a, b))),
            None => match (to_number(a), to_number(b)) {
                (Err(e), _) | (_, Err(e)) => Value::Error(e),
                (Ok(x), Ok(y)) => arithmetic(op, x, y),
            },
        },
    }
}

fn arithmetic(op: BinOp, x: f64, y: f64) -> Value {
    match op {
        BinOp::Add => finite(x + y),
        BinOp::Sub => finite(x - y),
        BinOp::Mul => finite(x * y),
        BinOp::Div if y == 0.0 => Value::Error(ExcelError::DivZero),
        BinOp::Div => finite(x / y),
        _ => power(x, y),
    }
}

fn power(x: f64, y: f64) -> Value {
    if x == 0.0 && y == 0.0 {
        return Value::Error(ExcelError::Num);
    }
    if x == 0.0 && y < 0.0 {
        return Value::Error(ExcelError::DivZero);
    }
    if x < 0.0 && y.fract() != 0.0 {
        return Value::Error(ExcelError::Num);
    }
    finite(x.powf(y))
}

fn rank(v: &Value) -> u8 {
    match v {
        Value::Number(_) => 0,
        Value::Text(_) => 1,
        _ => 2,
    }
}

/// An empty cell takes the type of the other side of a comparison.
fn fill<'a>(v: &'a Value, other: &Value) -> Cow<'a, Value> {
    if !matches!(v, Value::Empty) {
        return Cow::Borrowed(v);
    }
    Cow::Owned(match other {
        Value::Text(_) => Value::Text(String::new()),
        Value::Bool(_) => Value::Bool(false),
        _ => Value::Number(0.0),
    })
}

/// Excel ordering: number < text < boolean; empty takes the type of the other
/// side (0, "" or FALSE); text compares case-insensitively.
pub(crate) fn compare(a: &Value, b: &Value) -> Ordering {
    let (a, b) = (fill(a, b), fill(b, a));
    match (&*a, &*b) {
        (Value::Number(x), Value::Number(y)) => cmp_numbers(*x, *y),
        (Value::Text(x), Value::Text(y)) => cmp_text(x, y),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (x, y) => rank(x).cmp(&rank(y)),
    }
}

/// Numbers compared on their 15 significant digits.
pub(crate) fn cmp_numbers(x: f64, y: f64) -> Ordering {
    #[allow(clippy::float_cmp)] // exact fast path before the 15-digit rule
    if x == y {
        return Ordering::Equal;
    }
    round15(x)
        .partial_cmp(&round15(y))
        .unwrap_or(Ordering::Equal)
}

/// Lower-cased characters of `s` (no allocation).
pub(crate) fn lower_chars(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().flat_map(char::to_lowercase)
}

/// Case-insensitive text ordering (no allocation).
pub(crate) fn cmp_text(x: &str, y: &str) -> Ordering {
    lower_chars(x).cmp(lower_chars(y))
}

/// Rounds to 15 significant decimal digits (round-to-nearest on the exact
/// binary value, via a `{:.14e}` rendering), the precision Excel keeps when it
/// compares numbers. Approximation of Excel's rule, to be validated by the
/// cell-level oracle (Task 6): `0.1+0.2` and `0.3` compare equal. Integers
/// below 1e15 are already exact; the rendering uses a stack buffer.
pub(crate) fn round15(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() || (x.fract() == 0.0 && x.abs() < 1e15) {
        return x;
    }
    Sci15::of(x)
        .and_then(|s| s.as_str().parse().ok())
        .unwrap_or(x)
}

/// Excel's "cancellation snap" (Microsoft KB78113) for the FINAL `+`/`-` of a
/// cell's formula: if the operation effectively subtracts two nearly equal
/// numbers and the result is no larger than `2^-49` (about `1.8e-15`) of the
/// larger operand, the result is exactly zero. So `=0.5-0.4-0.1` is `0` but
/// `=1*(0.5-0.4-0.1)` keeps `-2.78e-17`. The threshold is an approximation of
/// Excel's behaviour (to be validated by the Task 6 oracle).
pub(crate) fn snap_cancellation(op: BinOp, left: &Value, right: &Value, result: Value) -> Value {
    const REL: f64 = 1.0 / 562_949_953_421_312.0; // 2^-49
    let (Value::Number(res), Ok(lhs), Ok(rhs)) = (&result, to_number(left), to_number(right))
    else {
        return result;
    };
    let cancels = match op {
        BinOp::Add => lhs * rhs < 0.0,
        _ => lhs * rhs > 0.0,
    };
    if cancels && *res != 0.0 && res.abs() <= REL * lhs.abs().max(rhs.abs()) {
        Value::Number(0.0)
    } else {
        result
    }
}
