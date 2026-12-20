//! `/api/v1/catalog/*`.

use axum::{Json, extract::State};
use proto::catalog::v1::VersionRef;
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    app::AppState,
    auth::Authed,
    dto::{FormSchemaDto, MatrixDto, VersionDto},
    errors::{ApiError, ErrorBody},
    extract::Query,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(versions))
        .routes(routes!(form_schema))
        .routes(routes!(pat_matrix))
}

/// List catalog versions, newest first.
#[utoipa::path(
    get, path = "/versions", tag = "catalog",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Versions", body = Vec<VersionDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn versions(
    who: Authed,
    State(s): State<AppState>,
) -> Result<Json<Vec<VersionDto>>, ApiError> {
    let list = s
        .clients
        .catalog
        .clone()
        .list_versions(who.request(()))
        .await?
        .into_inner();
    Ok(Json(list.versions.into_iter().map(Into::into).collect()))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct VersionQuery {
    /// Catalog version; the active one when omitted.
    version: Option<i64>,
}

/// Form schema of a catalog version.
#[utoipa::path(
    get, path = "/form-schema", tag = "catalog",
    security(("bearer_auth" = [])),
    params(VersionQuery),
    responses(
        (status = 200, description = "Form schema", body = FormSchemaDto),
        (status = 400, description = "Malformed query", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 404, description = "Unknown version", body = ErrorBody),
        (status = 422, description = "No active version", body = ErrorBody),
        (status = 500, description = "Catalog returned a malformed schema", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn form_schema(
    who: Authed,
    State(s): State<AppState>,
    Query(q): Query<VersionQuery>,
) -> Result<Json<FormSchemaDto>, ApiError> {
    let schema = s
        .clients
        .catalog
        .clone()
        .get_form_schema(who.request(VersionRef { version: q.version }))
        .await?
        .into_inner();
    Ok(Json(schema.try_into()?))
}

/// PAT applicability matrix (the last loaded one).
#[utoipa::path(
    get, path = "/matrix", tag = "catalog",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "PAT applicability matrix", body = MatrixDto),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 422, description = "Matrix not loaded", body = ErrorBody),
        (status = 500, description = "Catalog returned a malformed matrix", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn pat_matrix(who: Authed, State(s): State<AppState>) -> Result<Json<MatrixDto>, ApiError> {
    let matrix = s
        .clients
        .catalog
        .clone()
        .get_matrix(who.request(()))
        .await?
        .into_inner();
    Ok(Json(matrix.try_into()?))
}
