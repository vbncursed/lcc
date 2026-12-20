//! `POST /api/v1/calc`.

use axum::{Json, extract::State};
use proto::calc::v1::CalculateRequest;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::calc_params;
use crate::{
    app::AppState,
    auth::Authed,
    dto::{CalcBody, CalcResultDto},
    errors::{ApiError, ErrorBody},
    extract::JsonBody,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(calculate))
}

/// Calculate both pipeline variants for the given form values.
///
/// Params are validated against the form schema of the requested (or active)
/// catalog version first.
#[utoipa::path(
    post, path = "", tag = "calc",
    security(("bearer_auth" = [])),
    request_body = CalcBody,
    responses(
        (status = 200, description = "Result", body = CalcResultDto),
        (
            status = 400,
            description = "Invalid params; details.field names the field",
            body = ErrorBody
        ),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 404, description = "Unknown catalog version", body = ErrorBody),
        (status = 413, description = "Body over 1 MiB", body = ErrorBody),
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
async fn calculate(
    who: Authed,
    State(s): State<AppState>,
    JsonBody(body): JsonBody<CalcBody>,
) -> Result<Json<CalcResultDto>, ApiError> {
    let params = calc_params(&s, &who, &body).await?;
    let resp = s
        .clients
        .calc
        .clone()
        .calculate(who.request(CalculateRequest {
            params: Some(params),
            catalog_version: body.catalog_version,
        }))
        .await?
        .into_inner();
    Ok(Json(resp.try_into()?))
}
