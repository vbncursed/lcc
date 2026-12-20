//! `series` fields: ten non-negative shares, with Excel rounding for schedules.

use rust_decimal::Decimal;
use serde_json::{Value, value::RawValue};

use crate::{
    errors::ApiError,
    exact::{self, Leaf},
};

/// Number of yearly shares in a series.
pub const LEN: usize = 10;

/// Validates `raw` and returns the shares as canonical decimal strings.
pub fn check(key: &str, raw: &RawValue) -> Result<Value, ApiError> {
    let bad = |what: &str| ApiError::invalid_field(key, format!("field {key} {what}"));
    let items = exact::elements(raw).ok_or_else(|| bad("must be an array"))?;
    if items.len() != LEN {
        return Err(bad("must contain exactly 10 shares"));
    }
    let mut sum = Decimal::ZERO;
    let mut out = Vec::with_capacity(LEN);
    let mut shares = Vec::with_capacity(LEN);
    for item in &items {
        let (canon, share) = share(item).map_err(bad)?;
        sum = sum
            .checked_add(share)
            .ok_or_else(|| bad("shares sum too large"))?;
        out.push(Value::String(canon));
        shares.push(share);
    }
    if sum > Decimal::ONE && !equal_construction_split(key, &shares) {
        return Err(bad("shares must sum to at most 1"));
    }
    Ok(Value::Array(out))
}

/// Accept only the exact representation produced by Excel's 15-digit 1/N.
fn equal_construction_split(key: &str, shares: &[Decimal]) -> bool {
    if !matches!(key, "p109" | "p122") {
        return false;
    }
    let used = shares.iter().take_while(|share| !share.is_zero()).count();
    let Ok(count) = u32::try_from(used) else {
        return false;
    };
    if count == 0 {
        return false;
    }
    let expected = (Decimal::ONE / Decimal::from(count)).round_dp(15);
    shares[..used].iter().all(|share| *share == expected)
        && shares[used..].iter().all(Decimal::is_zero)
}

/// One share: its canonical text and value; `Err` says what is wrong.
fn share(item: &RawValue) -> Result<(String, Decimal), &'static str> {
    let text = match exact::leaf(item) {
        Leaf::Num(n) => n,
        Leaf::Str(s) => s.trim().to_owned(),
        Leaf::Other => return Err("shares must be numbers"),
    };
    let canon = exact::canonical_decimal(&text)
        .ok_or("shares must be plain decimals (no exponent, at most 28 digits)")?;
    if canon.starts_with('-') {
        return Err("shares must not be negative");
    }
    let d = Decimal::from_str_exact(&canon).map_err(|_| "share is out of range")?;
    Ok((canon, d))
}
