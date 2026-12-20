//! PAT applicability matrix as served by `GET /catalog/matrix`.

use proto::catalog::v1::Matrix;
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use super::{form::integral, rfc3339};
use crate::{convert::from_struct, errors::ApiError};

/// The PAT applicability matrix.
#[derive(Debug, Serialize, ToSchema)]
pub struct MatrixDto {
    /// File the matrix was loaded from.
    pub source: String,
    /// When it was loaded (RFC 3339, UTC).
    pub updated_at: String,
    pub sheets: Vec<SheetDto>,
}

/// One sheet of the matrix.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SheetDto {
    pub id: String,
    pub title: String,
    pub blocks: Vec<BlockDto>,
}

/// A part of a sheet, told apart by `kind`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum BlockDto {
    /// A table; the first `header_rows` rows are headers.
    Table {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        #[serde(deserialize_with = "integral")]
        header_rows: u32,
        rows: Vec<Vec<CellDto>>,
    },
    Heading {
        text: String,
    },
    Note {
        text: String,
    },
}

/// A table cell; a merged cell is kept only in its anchor position.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CellDto {
    pub text: String,
    #[serde(
        default,
        deserialize_with = "integral_opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub colspan: Option<u32>,
    #[serde(
        default,
        deserialize_with = "integral_opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub rowspan: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<ToneDto>,
}

/// [`integral`] for an optional number (protobuf `Struct` has only `f64`).
fn integral_opt<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    Option::<f64>::deserialize(d)?
        .map(|n| integral(serde_json::Value::from(n)))
        .transpose()
        .map_err(serde::de::Error::custom)
}

/// Applicability colour of a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ToneDto {
    Good,
    Conditional,
    Bad,
}

#[derive(Deserialize)]
struct Document {
    sheets: Vec<SheetDto>,
}

impl TryFrom<Matrix> for MatrixDto {
    type Error = ApiError;

    fn try_from(m: Matrix) -> Result<Self, ApiError> {
        let raw = m
            .data
            .as_ref()
            .ok_or_else(|| ApiError::internal("catalog returned a matrix without data"))
            .and_then(from_struct)?;
        let doc: Document = serde_json::from_value(raw)
            .map_err(|e| ApiError::internal(&format!("malformed matrix: {e}")))?;
        Ok(Self {
            source: m.source,
            updated_at: m.updated_at.as_ref().map_or_default(rfc3339),
            sheets: doc.sheets,
        })
    }
}
