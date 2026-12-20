//! Typed form schema v2 as served by `GET /catalog/form-schema`.

use std::collections::BTreeMap;

use proto::catalog::v1::FormSchema;
use serde::{Deserialize, Deserializer, Serialize, de};
use utoipa::ToSchema;

use crate::{convert::from_struct, errors::ApiError};

/// Form schema of a catalog version.
#[derive(Debug, Serialize, ToSchema)]
pub struct FormSchemaDto {
    /// Catalog version the schema belongs to.
    pub version: i64,
    pub schema: FormSchemaBody,
}

/// Body of form schema v2.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct FormSchemaBody {
    /// Always `2`.
    #[serde(deserialize_with = "version_2")]
    pub schema_version: u32,
    /// Fields in display order.
    pub fields: Vec<FormFieldDto>,
}

/// How a field takes part in a calculation request.
///
/// The `derived` flag says where the default comes from: `derived: true` means
/// the backend computes the default from the user's inputs and the schema
/// carries no sample value (`initial` is null); `derived: false` means
/// `initial` is the public default input.
///
/// - `input`: the user enters a value; omit the key to use the default
///   (`initial` when present, otherwise the value computed by the backend).
/// - `reference`: read-only, never accepted from clients (`read_only`).
/// - `override`: the user MAY send only an alternative value to replace the
///   default; omit the key to keep the default.
/// - `series`: ten shares (an array of 10 strings) instead of one value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum FieldMode {
    /// The user enters a value; omit the key to use the default (`initial` when
    /// present, otherwise the value computed by the backend).
    Input,
    /// Read-only; never accepted from clients (rejected with `read_only`).
    Reference,
    /// The user may send only an alternative value to replace the default; omit
    /// the key to keep the default.
    Override,
    /// Ten yearly shares (an array of 10 strings) instead of one value.
    Series,
}

/// Value type of a field: `select` (one of `options`, or of `options_by` for
/// the parent's value), `number` (plain decimal, a JSON number or numeric
/// string) or `text` (free text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    /// One of `options` (or of `options_by` for the parent's value).
    Select,
    /// Plain decimal number, sent as a JSON number or a numeric string.
    Number,
    /// Free text.
    Text,
}

/// Display units for a numeric value; API values remain unscaled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum NumberFormat {
    Number,
    Percent,
    Unknown,
}

/// Options of a field that depend on the value of another field.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OptionsBy {
    /// Id of the parent field.
    pub depends_on: String,
    /// Allowed values keyed by the parent's value. The parent's value in the
    /// same request is used, or the parent's `initial` when it is not sent.
    pub map: BTreeMap<String, Vec<String>>,
}

/// Public help text selected by the value of another field.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct HintBy {
    pub depends_on: String,
    pub map: BTreeMap<String, String>,
}

/// Initial value: one string, or ten strings for a `series` field.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum Initial {
    One(String),
    Many(Vec<String>),
}

/// One form field.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct FormFieldDto {
    /// Key to use in `params`, e.g. `p25`.
    pub id: String,
    /// Row number on the form.
    #[serde(deserialize_with = "integral")]
    pub row: u32,
    /// Section of the form.
    pub group: String,
    /// Subsection within the group.
    pub subgroup: String,
    pub label: String,
    /// Help text; may be empty.
    pub hint: String,
    /// The hint is a verified parameter-independent literal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint_static: Option<bool>,
    /// Help text selected by another field, if available.
    #[serde(default)]
    pub hint_by: Option<HintBy>,
    /// Read-only value selected by another field, if available.
    #[serde(default)]
    pub value_by: Option<HintBy>,
    pub mode: FieldMode,
    pub kind: FieldKind,
    /// Excel number format, when available.
    #[serde(default)]
    pub number_format: Option<NumberFormat>,
    /// Allowed values of a select; empty means unrestricted.
    pub options: Vec<String>,
    /// Present when the allowed values depend on another field.
    #[serde(default)]
    pub options_by: Option<OptionsBy>,
    /// Default value: a string, or an array of 10 strings for `series`.
    /// Absent (`null`) for derived fields: the schema carries no sample value.
    #[serde(default)]
    pub initial: Option<Initial>,
    /// Value is computed by the backend from the user's inputs; the schema
    /// carries no sample value.
    pub derived: bool,
    /// Shown only in the advanced view of the form.
    pub advanced: bool,
}

/// Accepts a non-negative integral number, including a float such as `25.0`
/// (protobuf `Struct` carries every number as `f64`).
pub(super) fn integral<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let n = f64::deserialize(d)?;
    let ok = n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&n);
    if ok {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Ok(n as u32)
    } else {
        Err(de::Error::custom(format!("{n} is not a u32")))
    }
}

/// `schema_version` must be exactly 2; the body is not built otherwise.
fn version_2<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    match integral(d)? {
        2 => Ok(2),
        other => Err(de::Error::custom(format!(
            "unsupported schema_version {other} (expected 2)"
        ))),
    }
}

impl TryFrom<FormSchema> for FormSchemaDto {
    type Error = ApiError;

    fn try_from(f: FormSchema) -> Result<Self, ApiError> {
        let raw = f
            .schema
            .as_ref()
            .ok_or_else(|| ApiError::internal("catalog returned a form schema without a body"))
            .and_then(from_struct)?;
        let mut schema = FormSchemaBody::deserialize(raw).map_err(|e| {
            ApiError::schema_unusable(f.version, &format!("malformed form schema: {e}"))
        })?;
        let scrub = export_model::ScrubRules::default();
        for field in &mut schema.fields {
            normalize_legacy_year(field);
            scrub_hint(field, &scrub);
            scrub_dependent_hints(field, &scrub);
        }
        Ok(Self {
            version: f.version,
            schema,
        })
    }
}

fn normalize_legacy_year(field: &mut FormFieldDto) {
    if field.id == "p113" && field.kind == FieldKind::Number {
        field.kind = FieldKind::Select;
        field.options = (1..=35).map(|year| year.to_string()).collect();
        field.number_format = None;
    }
}

fn scrub_hint(field: &mut FormFieldDto, scrub: &export_model::ScrubRules) {
    if field.id == "p56"
        || (field.id == "p75" && field.hint_static != Some(true))
        || (matches!(field.id.as_str(), "p22" | "p24" | "p30" | "p32") && field.hint_by.is_none())
        || field.hint.to_lowercase().contains(".local")
        || field.hint.to_lowercase().contains("http:")
        || field.hint.to_lowercase().contains("https:")
    {
        field.hint.clear();
    } else {
        field.hint = scrub.text(&field.hint);
    }
}

fn scrub_dependent_hints(field: &mut FormFieldDto, scrub: &export_model::ScrubRules) {
    if let Some(hints) = &mut field.hint_by {
        for hint in hints.map.values_mut() {
            *hint = scrub.text(hint);
        }
    }
}
