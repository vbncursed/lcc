//! Calculation result DTOs and their fallible conversion from the calc contract.

use std::collections::BTreeMap;

use prost_types::{Struct, Value, value::Kind};
use proto::calc::v1::{CalculateResponse, VariantResult};
use serde::Serialize;
use utoipa::ToSchema;

use crate::errors::ApiError;

/// Totals of one pipeline variant; amounts are decimal strings, thousand rubles.
#[derive(Debug, Serialize, ToSchema)]
pub struct VariantDto {
    pub capex: String,
    pub capex_smr: String,
    pub capex_mtr: String,
    pub opex: String,
    pub other_expenses: String,
    pub other_income: String,
    pub taxes: String,
    pub profit_payments: String,
    pub lcc: String,
    pub lcc_d: String,
    pub breakdown: BTreeMap<String, String>,
}

impl From<VariantResult> for VariantDto {
    fn from(v: VariantResult) -> Self {
        Self {
            capex: v.capex,
            capex_smr: v.capex_smr,
            capex_mtr: v.capex_mtr,
            opex: v.opex,
            other_expenses: v.other_expenses,
            other_income: v.other_income,
            taxes: v.taxes,
            profit_payments: v.profit_payments,
            lcc: v.lcc,
            lcc_d: v.lcc_d,
            breakdown: v.breakdown.into_iter().collect(),
        }
    }
}

/// Value of a form field as the model computed it: one string (decimal
/// number or text), or ten strings for a `series` field.
#[derive(Debug, Serialize, ToSchema, PartialEq, Eq)]
#[serde(untagged)]
pub enum FieldValue {
    One(String),
    Many(Vec<String>),
}

/// Model state of one form field.
#[derive(Debug, Serialize, ToSchema, PartialEq, Eq)]
pub struct FieldStateDto {
    /// The model's own value; present only for override fields.
    pub default: Option<String>,
    /// The value in effect for the submitted inputs; `null` when the model
    /// has none to show.
    pub effective: Option<FieldValue>,
    /// Current safe model description, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Calculation result for both variants.
#[derive(Debug, Serialize, ToSchema)]
pub struct CalcResultDto {
    pub catalog_version: i64,
    pub gpat: Option<VariantDto>,
    pub steel: Option<VariantDto>,
    /// Model values for every form field, keyed by field id.
    pub fields: BTreeMap<String, FieldStateDto>,
}

/// Why `fields` of a calc response is not in the documented shape.
#[derive(Debug, thiserror::Error)]
#[error("calc fields: {0}")]
struct Malformed(String);

fn text(v: &Value, what: &str) -> Result<String, Malformed> {
    match &v.kind {
        Some(Kind::StringValue(s)) => Ok(s.clone()),
        _ => Err(Malformed(format!("{what} is not a string"))),
    }
}

fn field_value(v: &Value, id: &str) -> Result<FieldValue, Malformed> {
    match &v.kind {
        Some(Kind::StringValue(s)) => Ok(FieldValue::One(s.clone())),
        Some(Kind::ListValue(l)) => l
            .values
            .iter()
            .map(|item| text(item, &format!("{id}.effective item")))
            .collect::<Result<_, _>>()
            .map(FieldValue::Many),
        _ => Err(Malformed(format!(
            "{id}.effective is neither a string nor a list"
        ))),
    }
}

fn field_state(id: &str, v: &Value) -> Result<FieldStateDto, Malformed> {
    let Some(Kind::StructValue(o)) = &v.kind else {
        return Err(Malformed(format!("{id} is not an object")));
    };
    if let Some(unknown) = o
        .fields
        .keys()
        .find(|k| !matches!(k.as_str(), "default" | "effective" | "hint"))
    {
        return Err(Malformed(format!("{id} has unexpected key {unknown}")));
    }
    Ok(FieldStateDto {
        default: o
            .fields
            .get("default")
            .map(|d| text(d, &format!("{id}.default")))
            .transpose()?,
        effective: o
            .fields
            .get("effective")
            .map(|e| field_value(e, id))
            .transpose()?,
        hint: o
            .fields
            .get("hint")
            .map(|h| text(h, &format!("{id}.hint")))
            .transpose()?,
    })
}

fn fields(s: Option<&Struct>) -> Result<BTreeMap<String, FieldStateDto>, Malformed> {
    s.map_or_else(
        || Ok(BTreeMap::new()),
        |s| {
            s.fields
                .iter()
                .map(|(id, v)| Ok((id.clone(), field_state(id, v)?)))
                .collect()
        },
    )
}

impl TryFrom<CalculateResponse> for CalcResultDto {
    type Error = ApiError;

    /// Never yields a partial result: a malformed `fields` is a 500 whose
    /// cause is only logged.
    fn try_from(r: CalculateResponse) -> Result<Self, ApiError> {
        let fields = fields(r.fields.as_ref()).map_err(|e| ApiError::internal(&e.to_string()))?;
        Ok(Self {
            catalog_version: r.catalog_version,
            gpat: r.gpat.map(Into::into),
            steel: r.steel.map(Into::into),
            fields,
        })
    }
}
