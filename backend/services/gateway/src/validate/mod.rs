//! Validation and normalisation of calculation params against form schema v2.

mod rules;
mod series;

use std::collections::HashMap;

use prost_types::Struct;
use serde_json::{Map, Value, value::RawValue};

use serde::Deserialize;

use crate::{
    dto::FormSchemaBody,
    errors::ApiError,
    exact::{self, Leaf},
};
use rules::{Field, Kind, Mode};

/// The schema cannot be used for validation.
#[derive(Debug, thiserror::Error)]
pub enum SchemaError {
    #[error("malformed form schema: {0}")]
    Malformed(String),
}

/// Field rules built from a catalog `FormSchema.schema` (version 2).
#[derive(Debug)]
pub struct FormRules(HashMap<String, Field>);

impl FormRules {
    /// Parses the catalog schema once (through the typed [`FormSchemaBody`]) into rules.
    ///
    /// # Errors
    /// [`SchemaError`] if `schema_version` is not 2 or a field is malformed.
    pub fn from_schema(schema: &Struct) -> Result<Self, SchemaError> {
        let json = crate::convert::from_struct(schema)
            .map_err(|_| SchemaError::Malformed("non-finite number".into()))?;
        let body =
            FormSchemaBody::deserialize(json).map_err(|e| SchemaError::Malformed(e.to_string()))?;
        rules::parse(&body).map(Self)
    }

    /// Checks `params` and returns it with numbers (and select values)
    /// normalised to strings, using the exact number text sent by the client.
    ///
    /// # Errors
    /// 400 with `details.field` for an unknown key, a value of the wrong
    /// kind, an inexact number, a disallowed option or a bad series;
    /// 400 `read_only` for a reference field; 400 if `params` is not an object.
    pub fn normalize(&self, params: &RawValue) -> Result<Map<String, Value>, ApiError> {
        let members = exact::members(params)
            .ok_or_else(|| ApiError::invalid("params must be a JSON object"))?;
        let mut out = Map::new();
        for (key, raw) in &members {
            out.insert(key.clone(), self.check_member(key, raw)?);
        }
        // Dependent lists are checked against the parent's value in the same
        // request, else the parent's `initial`. By design an absent
        // intermediate parent also falls back to its `initial`, so a request
        // like {"p22":"Вода","p26":"50"} is accepted even though p25's initial
        // does not belong to "Вода". The spec accepts this inconsistency; the
        // calc side must be robust to it.
        for (key, value) in &out {
            self.check_dependents(key, value, &out)?;
        }
        Ok(out)
    }

    /// One member of `params`, normalised.
    fn check_member(&self, key: &str, raw: &RawValue) -> Result<Value, ApiError> {
        let field = self
            .0
            .get(key)
            .ok_or_else(|| ApiError::invalid_field(key, format!("unknown field {key}")))?;
        let leaf = exact::leaf(raw);
        let leaf = if key == "p88" && matches!(leaf, Leaf::Str(_)) {
            Leaf::Str("Без учета ДТ".to_owned())
        } else {
            leaf
        };
        match field.mode {
            Mode::Reference => Err(ApiError::read_only(key)),
            Mode::Series => series::check(key, raw),
            Mode::Input | Mode::Override => Ok(Value::String(check_scalar(key, field, &leaf)?)),
        }
    }

    fn check_dependents(
        &self,
        key: &str,
        value: &Value,
        out: &Map<String, Value>,
    ) -> Result<(), ApiError> {
        let by = self
            .0
            .get(key)
            .ok_or_else(|| ApiError::internal("validated field vanished from the schema"))?
            .by
            .as_ref();
        match (by, value) {
            (Some(by), Value::String(text)) => self.check_dependent((key, text), by, out),
            _ => Ok(()),
        }
    }

    fn check_dependent(
        &self,
        (key, text): (&str, &str),
        by: &rules::DependsOn,
        out: &Map<String, Value>,
    ) -> Result<(), ApiError> {
        let parent = match out.get(&by.parent) {
            Some(Value::String(s)) => Some(s.as_str()),
            Some(_) => None,
            None => match self.0.get(&by.parent).and_then(|p| p.initial.as_deref()) {
                Some(initial) => Some(initial),
                // No value in the request and no default: nothing to check against.
                None => {
                    return Err(ApiError::invalid_field(
                        &by.parent,
                        format!("required to validate {key}"),
                    ));
                }
            },
        };
        let allowed = parent.and_then(|p| by.map.get(p)).ok_or_else(|| {
            ApiError::invalid_field(
                &by.parent,
                format!("value of {} does not allow any choice for {key}", by.parent),
            )
        })?;
        if allowed.iter().any(|a| a == text) {
            Ok(())
        } else {
            Err(ApiError::invalid_field(
                key,
                format!("field {key} is not one of the allowed options"),
            ))
        }
    }
}

fn scalar_text(value: &Leaf) -> Option<String> {
    match value {
        Leaf::Str(s) | Leaf::Num(s) => Some(s.clone()),
        Leaf::Other => None,
    }
}

fn check_scalar(key: &str, field: &Field, value: &Leaf) -> Result<String, ApiError> {
    let bad = |what: &str| ApiError::invalid_field(key, format!("field {key} {what}"));
    if key == "p113" {
        let year = check_number(value).map_err(bad)?;
        return if year.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n)) {
            Ok(year)
        } else {
            Err(bad("must be an integer between 1 and 35"))
        };
    }
    match field.kind {
        Kind::Number => check_number(value).map_err(bad),
        Kind::Select => check_select(field, value).map_err(bad),
        Kind::Text => match value {
            Leaf::Str(s) => Ok(s.clone()),
            _ => Err(bad("must be a string")),
        },
    }
}

fn check_number(value: &Leaf) -> Result<String, &'static str> {
    let text = match value {
        Leaf::Num(n) => n.as_str(),
        Leaf::Str(s) => s.trim(),
        Leaf::Other => return Err("must be a number"),
    };
    exact::canonical_decimal(text)
        .ok_or("must be a plain decimal number (no exponent, at most 28 digits)")
}

fn check_select(field: &Field, value: &Leaf) -> Result<String, &'static str> {
    let text = scalar_text(value).ok_or("must be a string or number")?;
    if field.options.is_empty() || field.options.contains(&text) {
        Ok(text)
    } else {
        Err("is not one of the allowed options")
    }
}

#[cfg(test)]
mod p88_tests {
    #![allow(clippy::unwrap_used)] // why: test assertions

    use super::*;

    #[test]
    fn p88_requires_a_schema_entry_and_keeps_mode_and_type_checks() {
        let field = Field {
            mode: Mode::Input,
            kind: Kind::Select,
            options: vec!["Без учета ДТ".into()],
            by: None,
            initial: None,
        };
        let rules = FormRules(HashMap::from([("p88".into(), field)]));
        let raw = |text: &str| serde_json::from_str::<Box<RawValue>>(text).unwrap();
        assert_eq!(
            rules.normalize(&raw(r#"{"p88":"old"}"#)).unwrap()["p88"],
            "Без учета ДТ"
        );
        assert!(rules.normalize(&raw(r#"{"p88":[]}"#)).is_err());
        assert!(rules.normalize(&raw(r#"{"p88":{}}"#)).is_err());
        assert!(
            FormRules(HashMap::new())
                .normalize(&raw(r#"{"p88":"old"}"#))
                .is_err()
        );
    }
}
