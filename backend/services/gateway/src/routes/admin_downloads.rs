//! `/api/v1/admin/downloads*`: the export journal, admin role only.

use axum::{
    Json,
    extract::{Path, State},
    response::Response,
};
use proto::downloads::v1::{GetFileRequest, ListRequest, SummaryRequest};
use serde::Deserialize;
use tonic::Code;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use super::{
    export::{XlsxFile, xlsx_response},
    paging::{page, search},
};
use crate::{
    app::AppState,
    auth::AdminOnly,
    dto::{DownloadDto, DownloadsPageDto, SummaryDto},
    errors::{ApiError, ErrorBody},
    extract::Query,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(downloads_summary))
        .routes(routes!(list_downloads))
        .routes(routes!(download_file))
}

/// Totals, the last 30 days and the ten most active users.
#[utoipa::path(
    get, path = "/downloads/summary", tag = "downloads",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Totals", body = SummaryDto),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 403, description = "Admin role required", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn downloads_summary(
    AdminOnly(a): AdminOnly,
    State(s): State<AppState>,
) -> Result<Json<SummaryDto>, ApiError> {
    let resp = s
        .clients
        .downloads
        .clone()
        .summary(a.request(SummaryRequest {}))
        .await?
        .into_inner();
    Ok(Json(resp.into()))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct DownloadsQuery {
    /// Only this user's exports (UUID).
    user_id: Option<String>,
    /// Substring of the email (at least 3 characters).
    query: Option<String>,
    /// Page size, 1 to 10; 10 when omitted.
    limit: Option<i64>,
    /// Rows to skip.
    offset: Option<i64>,
}

/// One page of the journal, newest first.
#[utoipa::path(
    get, path = "/downloads", tag = "downloads",
    security(("bearer_auth" = [])),
    params(DownloadsQuery),
    responses(
        (status = 200, description = "Journal page", body = DownloadsPageDto),
        (status = 400, description = "Bad filter or page", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 403, description = "Admin role required", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn list_downloads(
    AdminOnly(a): AdminOnly,
    State(s): State<AppState>,
    Query(q): Query<DownloadsQuery>,
) -> Result<Json<DownloadsPageDto>, ApiError> {
    let user_id = match q.user_id.filter(|u| !u.is_empty()) {
        Some(u) => parse_uuid("user_id", &u)?.to_string(),
        None => String::new(),
    };
    let query = search(q.query.as_deref())?;
    let p = page(q.limit, q.offset)?;
    let resp = s
        .clients
        .downloads
        .clone()
        .list(a.request(ListRequest {
            user_id,
            query,
            limit: p.limit(),
            offset: p.offset(),
        }))
        .await?
        .into_inner();
    Ok(Json(DownloadsPageDto {
        items: resp
            .items
            .into_iter()
            .map(DownloadDto::try_from)
            .collect::<Result<_, _>>()?,
        total: resp.total,
    }))
}

fn parse_uuid(field: &str, raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw)
        .map_err(|_| ApiError::invalid_field(field, format!("{field} is not a UUID")))
}

/// The stored workbook of one export.
#[utoipa::path(
    get, path = "/downloads/{id}/file", tag = "downloads",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Journal entry UUID")),
    responses(
        (
            status = 200,
            description = "The workbook",
            content_type = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            body = XlsxFile
        ),
        (status = 400, description = "Malformed id", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 403, description = "Admin role required", body = ErrorBody),
        (status = 404, description = "No such entry", body = ErrorBody),
        (status = 410, description = "Retention period over or file removed", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn download_file(
    AdminOnly(a): AdminOnly,
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let id = parse_uuid("id", &id)?;
    let resp = s
        .clients
        .downloads
        .clone()
        .get_file(a.request(GetFileRequest { id: id.to_string() }))
        .await
        .map_err(|e| match e.code() {
            Code::FailedPrecondition => {
                ApiError::gone("the file is no longer stored: its retention period is over")
            }
            _ => e.into(),
        })?
        .into_inner();
    xlsx_response(&resp.file_name, resp.data)
}
