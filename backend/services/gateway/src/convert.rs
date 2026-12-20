//! `serde_json` <-> `prost_types::Struct` conversion (policy: [`proto::structs`]).

use prost_types::Struct;
use serde_json::Value;

use crate::errors::ApiError;

pub use proto::structs::to_struct;

/// Protobuf `Struct` -> JSON object.
///
/// # Errors
/// 500 if the upstream sent a non-finite number.
pub fn from_struct(s: &Struct) -> Result<Value, ApiError> {
    proto::structs::from_struct(s).map_err(|e| ApiError::internal(&format!("upstream struct: {e}")))
}
