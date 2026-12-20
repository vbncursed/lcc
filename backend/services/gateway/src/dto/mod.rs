//! JSON request/response types (also the `OpenAPI` schemas).

mod calc;
mod downloads;
mod form;
mod matrix;

pub use calc::{CalcResultDto, FieldStateDto, FieldValue, VariantDto};

pub use downloads::{DownloadDto, DownloadsPageDto, SummaryDto, UsersPageDto};

pub use matrix::{BlockDto, CellDto, MatrixDto, SheetDto, ToneDto};

pub use form::{
    FieldKind, FieldMode, FormFieldDto, FormSchemaBody, FormSchemaDto, Initial, OptionsBy,
};

use proto::{
    assessments::v1::Assessment,
    auth::v1::{TokenPair, User},
    catalog::v1::Version,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};
use utoipa::ToSchema;

use crate::{convert::from_struct, errors::ApiError};

fn rfc3339(t: &prost_types::Timestamp) -> String {
    let nanos = u32::try_from(t.nanos).unwrap_or_default();
    chrono::DateTime::from_timestamp(t.seconds, nanos)
        .map_or_default(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

/// Email and password.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CredentialsBody {
    pub email: String,
    pub password: String,
}

/// Access token. The refresh token travels only in the `HttpOnly` cookie.
#[derive(Debug, Serialize, ToSchema)]
pub struct TokenPairDto {
    /// JWT for `Authorization: Bearer`.
    pub access_token: String,
    /// Expiry of the access token (RFC 3339, UTC).
    pub access_expires_at: String,
}

impl From<TokenPair> for TokenPairDto {
    fn from(p: TokenPair) -> Self {
        Self {
            access_token: p.access_token,
            access_expires_at: p.access_expires_at.as_ref().map_or_default(rfc3339),
        }
    }
}

/// A user account as shown to admins; never carries password data.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserDto {
    pub id: String,
    pub email: String,
    /// `user` or `admin`.
    pub role: String,
    pub active: bool,
    /// RFC 3339, UTC.
    pub created_at: String,
    /// Exports made by the user; `null` while the journal is unavailable.
    pub downloads_count: Option<i64>,
}

impl From<User> for UserDto {
    fn from(u: User) -> Self {
        Self {
            id: u.id,
            email: u.email,
            role: u.role,
            active: u.active,
            created_at: u.created_at.as_ref().map_or_default(rfc3339),
            downloads_count: None,
        }
    }
}

/// New account (no `Debug`: it holds a password).
#[derive(Deserialize, ToSchema)]
pub struct CreateUserBody {
    pub email: String,
    /// `user` or `admin`.
    pub role: String,
    /// At least 8 characters.
    pub password: String,
}

/// New password for an account (no `Debug`: it holds a password).
#[derive(Deserialize, ToSchema)]
pub struct ResetPasswordBody {
    /// At least 8 characters.
    pub new_password: String,
}

/// Enables or disables an account.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ActiveBody {
    pub active: bool,
}

/// Catalog version metadata.
#[derive(Debug, Serialize, ToSchema)]
pub struct VersionDto {
    pub id: i64,
    /// RFC 3339, UTC.
    pub created_at: String,
    pub source: String,
    pub active: bool,
}

impl From<Version> for VersionDto {
    fn from(v: Version) -> Self {
        Self {
            id: v.id,
            created_at: v.created_at.as_ref().map_or_default(rfc3339),
            source: v.source,
            active: v.active,
        }
    }
}

/// Calculation request.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CalcBody {
    /// Form values keyed by field id; numbers may be JSON numbers or numeric strings.
    #[schema(value_type = Object)]
    pub params: Box<RawValue>,
    /// Catalog version; the active one when omitted. Only admins may name a
    /// version other than the active one (others get 404).
    #[serde(default)]
    pub catalog_version: Option<i64>,
}

/// Saved assessment.
#[derive(Debug, Serialize, ToSchema)]
pub struct AssessmentDto {
    pub id: String,
    pub owner_id: String,
    pub title: String,
    pub number: i32,
    pub catalog_version: i64,
    #[schema(value_type = Object)]
    pub params: Value,
    #[schema(value_type = Object)]
    pub passport: Value,
    pub status: String,
    /// Present only when fetching a single assessment, and absent when
    /// `result_error` is set.
    pub result: Option<CalcResultDto>,
    /// Set instead of `result` when the saved inputs cannot be calculated.
    pub result_error: Option<ResultErrorDto>,
}

/// Why an assessment has no calculated result.
#[derive(Debug, Serialize, ToSchema)]
pub struct ResultErrorDto {
    /// Enum-like string: `not_calculable` (the catalog version or inputs do
    /// not allow evaluation) or `invalid_inputs` (calc rejected the saved
    /// inputs).
    #[schema(example = "not_calculable")]
    pub code: String,
    /// Fixed human-readable text; never contains calc diagnostics.
    pub message: String,
}

impl TryFrom<Assessment> for AssessmentDto {
    type Error = ApiError;

    fn try_from(a: Assessment) -> Result<Self, ApiError> {
        let obj = |s: &Option<prost_types::Struct>| {
            s.as_ref()
                .map_or_else(|| Ok(Value::Object(serde_json::Map::new())), from_struct)
        };
        let result = a.result.map(CalcResultDto::try_from).transpose()?;
        Ok(Self {
            params: obj(&a.params)?,
            passport: obj(&a.passport)?,
            id: a.id,
            owner_id: a.owner_id,
            title: a.title,
            number: a.number,
            catalog_version: a.catalog_version,
            status: a.status,
            result,
            result_error: a.result_error.map(|e| ResultErrorDto {
                code: e.code,
                message: e.message,
            }),
        })
    }
}

/// New assessment.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBody {
    pub title: String,
    #[schema(value_type = Object)]
    pub params: Box<RawValue>,
    /// Passport values; JSON numbers are stored as exact decimal strings. Empty when omitted.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub passport: Option<Box<RawValue>>,
}

/// Full replacement of the editable fields.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateBody {
    pub title: String,
    #[schema(value_type = Object)]
    pub params: Box<RawValue>,
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub passport: Option<Box<RawValue>>,
    pub status: String,
}

/// Turns an optional passport into a `Struct`, requiring an object.
///
/// JSON numbers become exact decimal strings; nothing passes through `f64`.
///
/// # Errors
/// 400 if the passport is not an object or holds an unrepresentable number.
pub fn passport_struct(p: Option<&RawValue>) -> Result<prost_types::Struct, ApiError> {
    let Some(raw) = p else {
        return Ok(prost_types::Struct::default());
    };
    match crate::exact::to_value(raw, "passport")? {
        Value::Object(m) => Ok(crate::convert::to_struct(&m)),
        Value::Null => Ok(prost_types::Struct::default()),
        _ => Err(ApiError::invalid_field(
            "passport",
            "passport must be a JSON object",
        )),
    }
}
