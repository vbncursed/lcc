//! Exact handling of JSON numbers: no value ever passes through `f64`.

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde_json::{Map, Value, value::RawValue};

use crate::errors::ApiError;

/// Canonical decimal string for `text`, which must match `-?\d+(\.\d+)?`.
///
/// Exponents, `_`, a leading `+` and a bare `.5` are rejected, as is anything
/// `Decimal` cannot hold exactly (more than 28 significant digits).
#[must_use]
pub fn canonical_decimal(text: &str) -> Option<String> {
    let body = text.strip_prefix('-').unwrap_or(text);
    let (int, frac) = body
        .split_once('.')
        .map_or((body, None), |(i, f)| (i, Some(f)));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(int) || frac.is_some_and(|f| !digits(f)) {
        return None;
    }
    let d = Decimal::from_str_exact(text).ok()?;
    let s = d.normalize().to_string();
    // `-0` and `-0.0` canonicalise to `0`.
    Some(if s == "-0" { "0".to_owned() } else { s })
}

/// A scalar leaf as written by the client.
pub enum Leaf {
    Str(String),
    /// Exact source text of a JSON number.
    Num(String),
    Other,
}

/// Classifies a raw JSON value without interpreting numbers.
#[must_use]
pub fn leaf(raw: &RawValue) -> Leaf {
    let text = raw.get().trim();
    match text.chars().next() {
        Some('"') => serde_json::from_str::<String>(text).map_or(Leaf::Other, Leaf::Str),
        Some(c) if c == '-' || c.is_ascii_digit() => Leaf::Num(text.to_owned()),
        _ => Leaf::Other,
    }
}

/// Splits a raw JSON object into its raw members; `None` if not an object.
#[must_use]
pub fn members(raw: &RawValue) -> Option<BTreeMap<String, Box<RawValue>>> {
    parse_opened_by('{', raw)
}

/// Splits a raw JSON array into its raw elements; `None` if not an array.
#[must_use]
pub fn elements(raw: &RawValue) -> Option<Vec<Box<RawValue>>> {
    parse_opened_by('[', raw)
}

/// Parses `raw` as `T` only when it opens with `open`; anything else (or invalid JSON) is `None`.
fn parse_opened_by<T: serde::de::DeserializeOwned>(open: char, raw: &RawValue) -> Option<T> {
    raw.get()
        .trim_start()
        .starts_with(open)
        .then(|| serde_json::from_str(raw.get()).ok())
        .flatten()
}

/// Converts raw JSON to a `Value` where every number is a canonical decimal string.
///
/// # Errors
/// 400 naming `field` for malformed JSON or a number that is not an exact
/// plain decimal.
pub fn to_value(raw: &RawValue, field: &str) -> Result<Value, ApiError> {
    let text = raw.get().trim();
    let bad = |what: &str| ApiError::invalid_field(field, format!("{field}: {what}"));
    match text.chars().next() {
        Some('{') => object_value(raw, field),
        Some('[') => {
            let items: Vec<Box<RawValue>> =
                serde_json::from_str(text).map_err(|_| bad("malformed array"))?;
            items
                .iter()
                .map(|v| to_value(v, field))
                .collect::<Result<_, _>>()
                .map(Value::Array)
        }
        _ => leaf_value(raw, field),
    }
}

fn object_value(raw: &RawValue, field: &str) -> Result<Value, ApiError> {
    let members = members(raw)
        .ok_or_else(|| ApiError::invalid_field(field, format!("{field}: malformed object")))?;
    let mut out = Map::new();
    for (k, v) in members {
        out.insert(k, to_value(&v, field)?);
    }
    Ok(Value::Object(out))
}

fn leaf_value(raw: &RawValue, field: &str) -> Result<Value, ApiError> {
    let bad = |what: &str| ApiError::invalid_field(field, format!("{field}: {what}"));
    match leaf(raw) {
        Leaf::Str(s) => Ok(Value::String(s)),
        Leaf::Num(n) => canonical_decimal(&n)
            .map(Value::String)
            .ok_or_else(|| bad("number must be a plain decimal with at most 28 digits")),
        Leaf::Other => serde_json::from_str(raw.get().trim()).map_err(|_| bad("malformed value")),
    }
}

#[cfg(test)]
mod tests {
    use super::{elements, members};
    use serde_json::value::RawValue;

    fn raw(text: &str) -> Box<RawValue> {
        RawValue::from_string(text.to_owned()).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    #[test]
    fn containers_split_and_everything_else_is_none() {
        assert_eq!(members(&raw(r#" {"a": 1.50}"#)).map(|m| m.len()), Some(1));
        assert_eq!(elements(&raw(" [1, 2]")).map(|e| e.len()), Some(2));
        assert!(members(&raw("[1]")).is_none());
        assert!(elements(&raw(r#"{"a":1}"#)).is_none());
        assert!(members(&raw("5")).is_none());
        assert!(elements(&raw(r#""x""#)).is_none());
    }
}
