//! `POST /api/v1/export`: the Excel workbook for the given form values.

use std::time::Duration;

use axum::{
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use proto::{calc::v1::ExportRequest, downloads::v1::RecordRequest};
use tonic::{Code, Status};
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{
        KnownFormat, RefOr, SchemaFormat,
        schema::{ObjectBuilder, Schema, Type},
    },
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::calc_params;
use crate::{
    app::AppState,
    auth::Authed,
    convert,
    dto::CalcBody,
    errors::{ApiError, ErrorBody},
    extract::JsonBody,
};

pub(super) const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
/// Client decode limit for the `Export` response.
const MAX_XLSX: usize = 16 * 1024 * 1024;
const MAX_EXPORT_RESPONSE: usize = MAX_XLSX + 2 * 1024 * 1024;
/// How long the response may wait for the journal write.
const RECORD_TIMEOUT: Duration = Duration::from_secs(5);
const FALLBACK_NAME: &str = "lcc.xlsx";

/// The `.xlsx` package.
pub(super) struct XlsxFile;

impl PartialSchema for XlsxFile {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(Type::String)
            .format(Some(SchemaFormat::KnownFormat(KnownFormat::Binary)))
            .into()
    }
}

impl ToSchema for XlsxFile {}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(export))
}

/// Export the calculation for the given form values as an Excel workbook.
///
/// Params are validated exactly like `/calc`. The file has the three user sheets;
/// formulas stay only where they read those sheets, everything else is a value.
#[utoipa::path(
    post, path = "", tag = "export",
    security(("bearer_auth" = [])),
    request_body = CalcBody,
    responses(
        (
            status = 200,
            description = "The workbook",
            content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            body = XlsxFile,
            headers((
                "Content-Disposition" = String,
                description = "attachment; filename=\"lcc-<YYYY-MM-DD>.xlsx\""
            ))
        ),
        (
            status = 400,
            description = "Invalid params; details.field names the field",
            body = ErrorBody
        ),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 404, description = "Unknown catalog version", body = ErrorBody),
        (status = 413, description = "Body over 1 MiB", body = ErrorBody),
        (
            status = 422,
            description = "Catalog does not cover the combination, or this catalog version has no \
            export template",
            body = ErrorBody
        ),
        (status = 500, description = "Internal error", body = ErrorBody),
        (
            status = 501,
            description = "Calculation service does not support export",
            body = ErrorBody
        ),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn export(
    who: Authed,
    State(s): State<AppState>,
    JsonBody(body): JsonBody<CalcBody>,
) -> Result<Response, ApiError> {
    let params = calc_params(&s, &who, &body).await?;
    // The journal is less important than the export: a params the journal cannot show is "{}".
    let params_json = convert::from_struct(&params).map_or_else(
        |e| {
            tracing::warn!(error = ?e, "export params could not be journaled");
            "{}".to_owned()
        },
        |v| v.to_string(),
    );
    let resp = s
        .clients
        .calc
        .clone()
        .max_decoding_message_size(MAX_EXPORT_RESPONSE)
        .export(who.request(ExportRequest {
            params: Some(params),
            catalog_version: body.catalog_version,
        }))
        .await
        .map_err(map_status)?
        .into_inner();
    if resp.xlsx.len() > MAX_XLSX {
        return Err(ApiError::internal("export file exceeds size limit"));
    }
    let params_json = journal_params(resp.effective_params.as_ref()).unwrap_or_else(|| {
        tracing::warn!(
            "export effective parameters are absent or invalid; recording submitted parameters"
        );
        params_json
    });
    record(&s, &who, params_json, &resp).await;
    xlsx_response(&resp.file_name, resp.xlsx)
}

fn journal_params(snapshot: Option<&prost_types::Struct>) -> Option<String> {
    let value = convert::from_struct(snapshot?).ok()?;
    let fields = value.as_object()?;
    let valid = fields.values().all(|value| match value {
        serde_json::Value::String(_) => true,
        serde_json::Value::Array(items) => items.iter().all(serde_json::Value::is_string),
        _ => false,
    });
    let json = value.to_string();
    (valid && json.len() <= proto::MAX_JOURNAL_PARAMS_BYTES).then_some(json)
}

/// 200 with the workbook as an attachment; `no-store`, the name is sanitised.
pub(super) fn xlsx_response(file_name: &str, data: Vec<u8>) -> Result<Response, ApiError> {
    let disposition = HeaderValue::from_str(&format!(
        "attachment; filename=\"{}\"",
        safe_name(file_name)
    ))
    .map_err(|e| ApiError::internal(&e.to_string()))?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(XLSX)),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        data,
    )
        .into_response())
}

/// Journals the export. Never fails the request: errors and a slow `downloads` only warn.
async fn record(
    s: &AppState,
    who: &Authed,
    params_json: String,
    resp: &proto::calc::v1::ExportResponse,
) {
    let req = who.request(RecordRequest {
        user_id: who.user_id.to_string(),
        user_email: journal_email(who),
        catalog_version: resp.catalog_version,
        params_json,
        file_name: resp.file_name.clone(),
        file: resp.xlsx.clone(),
    });
    let failure =
        match tokio::time::timeout(RECORD_TIMEOUT, s.clients.downloads.clone().record(req)).await {
            Ok(Ok(_)) => return,
            Ok(Err(e)) => e.to_string(),
            Err(_) => "timed out".to_owned(),
        };
    tracing::warn!(error = %failure, "recording the export failed");
}

/// downloads rejects an empty email; old tokens have none, so the user id stands in (deliberate:
/// the journal row stays attributable instead of the export failing).
fn journal_email(who: &Authed) -> String {
    if who.email.is_empty() {
        who.user_id.to_string()
    } else {
        who.email.clone()
    }
}

/// Only plain ASCII names pass; anything else becomes [`FALLBACK_NAME`].
fn safe_name(name: &str) -> &str {
    let ok = !name.is_empty()
        && name.len() <= 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if ok { name } else { FALLBACK_NAME }
}

/// Like `/calc`, but calc's text is never passed on: `INVALID_ARGUMENT` keeps
/// only the field name and `FAILED_PRECONDITION` gets a fixed message.
fn map_status(s: Status) -> ApiError {
    match s.code() {
        Code::InvalidArgument => match field_of(s.message()) {
            Some(f) => ApiError::invalid_field(f, format!("invalid value of field {f}")),
            None => ApiError::invalid("invalid input for the export"),
        },
        Code::FailedPrecondition => ApiError::from(Status::failed_precondition(
            "the catalog does not cover this combination",
        )),
        _ => s.into(),
    }
}

/// Field id from calc's "invalid value of field <id>: ..." message.
fn field_of(msg: &str) -> Option<&str> {
    let rest = msg.split_once("field ")?.1;
    let id = rest
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .next()?;
    (!id.is_empty()).then_some(id)
}
