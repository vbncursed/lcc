//! `/api/v1/assessments/*`.

use axum::{
    Json,
    extract::{Path, State},
};
use proto::assessments::v1::{
    CreateRequest, GetRequest, ListRequest, RecalculateRequest, UpdateRequest,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::form_rules;
use crate::{
    app::AppState,
    auth::Authed,
    convert::to_struct,
    dto::{AssessmentDto, CreateBody, UpdateBody, passport_struct},
    errors::{ApiError, ErrorBody},
    extract::{JsonBody, Query},
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list, create))
        .routes(routes!(get_one, update))
        .routes(routes!(recalculate))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListQuery {
    /// Page size, 1 to 200; 50 when omitted.
    limit: Option<i32>,
    /// Assessments to skip; 0 when omitted.
    offset: Option<i32>,
}

/// List the caller's assessments (latest number of each, without results).
#[utoipa::path(
    get, path = "", tag = "assessments",
    security(("bearer_auth" = [])),
    params(ListQuery),
    responses(
        (
            status = 200,
            description = "One page of assessments, newest first",
            body = Vec<AssessmentDto>
        ),
        (status = 400, description = "Malformed query or page out of range", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 500, description = "Internal error", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn list(
    who: Authed,
    State(s): State<AppState>,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<AssessmentDto>>, ApiError> {
    let resp = s
        .clients
        .assessments
        .clone()
        .list(who.request(ListRequest {
            limit: q.limit.unwrap_or_default(),
            offset: q.offset.unwrap_or_default(),
        }))
        .await?
        .into_inner();
    Ok(Json(
        resp.assessments
            .into_iter()
            .map(AssessmentDto::try_from)
            .collect::<Result<_, _>>()?,
    ))
}

/// Create an assessment on the active catalog version.
#[utoipa::path(
    post, path = "", tag = "assessments",
    security(("bearer_auth" = [])),
    request_body = CreateBody,
    responses(
        (status = 200, description = "Created assessment", body = AssessmentDto),
        (
            status = 400,
            description = "Invalid input; details.field names the field",
            body = ErrorBody
        ),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 413, description = "Body over 1 MiB", body = ErrorBody),
        (
            status = 422,
            description = "No active catalog version, or the user already has 200 assessments",
            body = ErrorBody
        ),
        (status = 500, description = "Internal error", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn create(
    who: Authed,
    State(s): State<AppState>,
    JsonBody(b): JsonBody<CreateBody>,
) -> Result<Json<AssessmentDto>, ApiError> {
    let rules = form_rules(&s, &who, None).await?;
    let params = rules.normalize(&b.params)?;
    let passport = passport_struct(b.passport.as_deref())?;
    let created = s
        .clients
        .assessments
        .clone()
        .create(who.request(CreateRequest {
            title: b.title,
            params: Some(to_struct(&params)),
            passport: Some(passport),
        }))
        .await?
        .into_inner();
    Ok(Json(created.try_into()?))
}

/// Get the latest number of an assessment with its calculated result.
///
/// `result` can be absent when the saved inputs cannot be calculated (calc
/// reports a failed precondition or invalid arguments); `result_error` is then
/// set with `code` `not_calculable` or `invalid_inputs`. Other calc failures
/// are returned as errors.
#[utoipa::path(
    get, path = "/{id}", tag = "assessments",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Assessment UUID")),
    responses(
        (
            status = 200,
            description = "Assessment with `result`, or with `result_error` instead when the saved \
            inputs cannot be calculated",
            body = AssessmentDto
        ),
        (
            status = 400,
            description = "Malformed id, or stored params rejected by calc",
            body = ErrorBody
        ),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 404, description = "Not found", body = ErrorBody),
        (status = 422, description = "Catalog does not cover the combination", body = ErrorBody),
        (status = 500, description = "Internal error", body = ErrorBody),
        (
            status = 501,
            description = "Calculation service unavailable for this operation",
            body = ErrorBody
        ),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn get_one(
    who: Authed,
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<AssessmentDto>, ApiError> {
    let a = s
        .clients
        .assessments
        .clone()
        .get(who.request(GetRequest {
            id,
            skip_result: false,
        }))
        .await?
        .into_inner();
    Ok(Json(a.try_into()?))
}

/// Replace the editable fields of the latest number.
///
/// Params are validated against the form schema of the assessment's pinned
/// catalog version.
#[utoipa::path(
    put, path = "/{id}", tag = "assessments",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Assessment UUID")),
    request_body = UpdateBody,
    responses(
        (status = 200, description = "Updated assessment", body = AssessmentDto),
        (
            status = 400,
            description = "Invalid input; details.field names the field",
            body = ErrorBody
        ),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 404, description = "Not found", body = ErrorBody),
        (status = 409, description = "Concurrent modification", body = ErrorBody),
        (status = 413, description = "Body over 1 MiB", body = ErrorBody),
        (status = 422, description = "Catalog version unusable", body = ErrorBody),
        (status = 500, description = "Internal error", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn update(
    who: Authed,
    State(s): State<AppState>,
    Path(id): Path<String>,
    JsonBody(b): JsonBody<UpdateBody>,
) -> Result<Json<AssessmentDto>, ApiError> {
    // The pinned version is only known to assessments; Get also checks
    // ownership. `skip_result` keeps calc out of the edit path.
    let current = s
        .clients
        .assessments
        .clone()
        .get(who.request(GetRequest {
            id: id.clone(),
            skip_result: true,
        }))
        .await?
        .into_inner();
    let rules = form_rules(&s, &who, Some(current.catalog_version)).await?;
    let params = rules.normalize(&b.params)?;
    let passport = passport_struct(b.passport.as_deref())?;
    let updated = s
        .clients
        .assessments
        .clone()
        .update(who.request(UpdateRequest {
            id,
            title: b.title,
            params: Some(to_struct(&params)),
            passport: Some(passport),
            status: b.status,
            expected_catalog_version: Some(current.catalog_version),
        }))
        .await?
        .into_inner();
    Ok(Json(updated.try_into()?))
}

/// Create the next number of an assessment on the active catalog version.
#[utoipa::path(
    post, path = "/{id}/recalculate", tag = "assessments",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "Assessment UUID")),
    responses(
        (status = 200, description = "New number of the assessment", body = AssessmentDto),
        (status = 400, description = "Malformed id", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 404, description = "Not found", body = ErrorBody),
        (status = 409, description = "Concurrent modification", body = ErrorBody),
        (status = 422, description = "No active catalog version", body = ErrorBody),
        (status = 500, description = "Internal error", body = ErrorBody),
        (
            status = 501,
            description = "Calculation service unavailable for this operation",
            body = ErrorBody
        ),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn recalculate(
    who: Authed,
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<AssessmentDto>, ApiError> {
    let a = s
        .clients
        .assessments
        .clone()
        .recalculate(who.request(RecalculateRequest { id }))
        .await?
        .into_inner();
    Ok(Json(a.try_into()?))
}
