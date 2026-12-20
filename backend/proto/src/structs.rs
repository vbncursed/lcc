//! `serde_json` <-> `prost_types::Struct`, the one place that decides how
//! numbers cross the wire.
//!
//! Number policy: protobuf `Struct` numbers are `f64`.
//! - JSON -> `Struct`: every number is converted with `as_f64`, so integers
//!   beyond 2^53 lose precision (money and other exact values travel as
//!   decimal strings, never as numbers).
//! - `Struct` -> JSON: a finite integral number below 2^53 becomes a JSON
//!   integer (`7`, not `7.0`); other finite numbers stay floats; NaN or
//!   infinity is an error, never silently `null` or `0`.

use prost_types::{ListValue, Struct, Value as PbValue, value::Kind};
use serde_json::{Map, Number, Value};

/// Largest magnitude below which an `f64` holds an exact integer.
const EXACT_INT: f64 = 9_007_199_254_740_992.0;

/// A `Struct` held NaN or infinity, which JSON cannot represent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("non-finite number")]
pub struct NonFinite;

/// JSON number from an `f64` (integer when exact), `None` if not finite.
#[must_use]
pub fn number(n: f64) -> Option<Number> {
    if n.fract() == 0.0 && n.abs() < EXACT_INT {
        // Exact by the range check above.
        #[allow(clippy::cast_possible_truncation)]
        return Some(Number::from(n as i64));
    }
    Number::from_f64(n)
}

/// JSON object -> `Struct`.
#[must_use]
pub fn to_struct(map: &Map<String, Value>) -> Struct {
    Struct {
        fields: map.iter().map(|(k, v)| (k.clone(), to_pb(v))).collect(),
    }
}

/// Any JSON value -> protobuf `Value`.
#[must_use]
pub fn to_pb(value: &Value) -> PbValue {
    let kind = match value {
        Value::Null => Kind::NullValue(0),
        Value::Bool(b) => Kind::BoolValue(*b),
        // `as_f64` is always `Some` without serde_json's `arbitrary_precision`.
        Value::Number(n) => Kind::NumberValue(n.as_f64().unwrap_or_default()),
        Value::String(s) => Kind::StringValue(s.clone()),
        Value::Array(a) => Kind::ListValue(ListValue {
            values: a.iter().map(to_pb).collect(),
        }),
        Value::Object(o) => Kind::StructValue(to_struct(o)),
    };
    PbValue { kind: Some(kind) }
}

/// `Struct` -> JSON object.
///
/// # Errors
/// [`NonFinite`] if any number is NaN or infinite.
pub fn from_struct(s: &Struct) -> Result<Value, NonFinite> {
    s.fields
        .iter()
        .map(|(k, v)| Ok((k.clone(), from_pb(v)?)))
        .collect::<Result<Map<_, _>, NonFinite>>()
        .map(Value::Object)
}

/// Protobuf `Value` -> JSON (an unset kind is `null`).
///
/// # Errors
/// [`NonFinite`] if any number is NaN or infinite.
pub fn from_pb(v: &PbValue) -> Result<Value, NonFinite> {
    Ok(match &v.kind {
        None | Some(Kind::NullValue(_)) => Value::Null,
        Some(Kind::BoolValue(b)) => Value::Bool(*b),
        Some(Kind::NumberValue(n)) => Value::Number(number(*n).ok_or(NonFinite)?),
        Some(Kind::StringValue(s)) => Value::String(s.clone()),
        Some(Kind::ListValue(l)) => {
            Value::Array(l.values.iter().map(from_pb).collect::<Result<_, _>>()?)
        }
        Some(Kind::StructValue(s)) => from_struct(s)?,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn num(n: f64) -> Struct {
        Struct {
            fields: [(
                "n".to_owned(),
                PbValue {
                    kind: Some(Kind::NumberValue(n)),
                },
            )]
            .into(),
        }
    }

    #[test]
    fn nested_values_round_trip() {
        let v = json!({"a": [1.5, "x", true, null, {"b": 2}], "d": "12.50"});
        let map = v.as_object().cloned().unwrap_or_default();
        assert_eq!(from_struct(&to_struct(&map)), Ok(v));
    }

    #[test]
    fn integral_numbers_below_2_pow_53_are_integers_beyond_are_floats() {
        assert_eq!(from_struct(&num(7.0)), Ok(json!({"n": 7})));
        assert!(from_struct(&num(7.0)).is_ok_and(|v| v["n"].is_i64()));
        // 2^53 + 2 stays a float; as input, i64 beyond 2^53 rounds through f64.
        assert!(from_struct(&num(9_007_199_254_740_994.0)).is_ok_and(|v| v["n"].is_f64()));
        let round = from_struct(&to_struct(
            json!({"n": 9_007_199_254_740_993_i64})
                .as_object()
                .unwrap_or(&Map::new()),
        ));
        assert!(round.is_ok_and(|v| v["n"].as_f64() == Some(9_007_199_254_740_992.0)));
    }

    #[test]
    fn non_finite_is_an_error() {
        for n in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(from_struct(&num(n)), Err(NonFinite));
        }
    }

    #[test]
    fn unset_kind_is_null() {
        assert_eq!(from_pb(&PbValue { kind: None }), Ok(Value::Null));
    }
}
