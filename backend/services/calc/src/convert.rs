//! Conversions between protobuf `Struct`s and the model's JSON values.

use std::collections::BTreeMap;

use prost_types::{ListValue, Struct, Value as PbValue, value::Kind};
use serde_json::{Map, Value as Json};
use tonic::Status;

use crate::model::{FieldState, FieldValue};

/// `params` as a JSON object. Struct numbers are `f64`; integral ones become
/// JSON integers so that they print as `7`, not `7.0`.
///
/// # Errors
/// `INVALID_ARGUMENT` for a non-finite number, a missing value or a nested
/// object (a form value is a string, number, bool or a list of them).
pub fn params_to_json(params: Option<&Struct>) -> Result<Map<String, Json>, Status> {
    let Some(params) = params else {
        return Ok(Map::new());
    };
    params
        .fields
        .iter()
        .map(|(k, v)| Ok((k.clone(), value_to_json(k, v)?)))
        .collect()
}

fn bad_value(field: &str, why: &str) -> Status {
    Status::invalid_argument(format!("invalid value of field {field}: {why}"))
}

fn value_to_json(field: &str, v: &PbValue) -> Result<Json, Status> {
    match v
        .kind
        .as_ref()
        .ok_or_else(|| bad_value(field, "no value"))?
    {
        Kind::StringValue(s) => Ok(Json::String(s.clone())),
        Kind::BoolValue(b) => Ok(Json::Bool(*b)),
        Kind::NumberValue(n) => proto::structs::number(*n)
            .map(Json::Number)
            .ok_or_else(|| bad_value(field, "not a finite number")),
        Kind::ListValue(l) => l
            .values
            .iter()
            .map(|item| value_to_json(field, item))
            .collect::<Result<_, _>>()
            .map(Json::Array),
        Kind::NullValue(_) | Kind::StructValue(_) => Err(bad_value(
            field,
            "expected a string, number, boolean or list",
        )),
    }
}

fn string(s: &str) -> PbValue {
    PbValue {
        kind: Some(Kind::StringValue(s.to_owned())),
    }
}

fn field_value(v: &FieldValue) -> PbValue {
    match v {
        FieldValue::One(s) => string(s),
        FieldValue::Many(items) => PbValue {
            kind: Some(Kind::ListValue(ListValue {
                values: items.iter().map(|s| string(s)).collect(),
            })),
        },
    }
}

/// `fields` of the response: `id -> { default?, effective? }`.
#[must_use]
pub fn fields_to_struct(fields: &BTreeMap<String, FieldState>) -> Struct {
    let object = |state: &FieldState| {
        let mut o = Struct::default();
        if let Some(d) = &state.default {
            o.fields.insert("default".to_owned(), string(d));
        }
        if let Some(e) = &state.effective {
            o.fields.insert("effective".to_owned(), field_value(e));
        }
        if let Some(h) = &state.hint {
            o.fields.insert("hint".to_owned(), string(h));
        }
        PbValue {
            kind: Some(Kind::StructValue(o)),
        }
    };
    Struct {
        fields: fields
            .iter()
            .map(|(id, state)| (id.clone(), object(state)))
            .collect(),
    }
}

/// Effective values only, keyed by field id for the export journal.
#[must_use]
pub fn effective_to_struct(fields: &BTreeMap<String, FieldState>) -> Struct {
    Struct {
        fields: fields
            .iter()
            .filter_map(|(id, state)| {
                state
                    .effective
                    .as_ref()
                    .map(|value| (id.clone(), field_value(value)))
            })
            .collect(),
    }
}
