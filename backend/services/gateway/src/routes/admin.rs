//! `/api/v1/admin/*`: user management, admin role only.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use proto::{
    auth::v1::{CreateUserRequest, ListUsersRequest, ResetPasswordRequest, SetActiveRequest},
    downloads::v1::CountByUsersRequest,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use super::{
    admin_downloads,
    paging::{page, search},
};
use crate::{
    app::AppState,
    auth::{AdminOnly, Authed},
    dto::{ActiveBody, CreateUserBody, ResetPasswordBody, UserDto, UsersPageDto},
    errors::{ApiError, ErrorBody},
    extract::{JsonBody, Query},
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_users, create_user))
        .routes(routes!(reset_password))
        .routes(routes!(set_active))
        .merge(admin_downloads::router())
}

/// UNAVAILABLE means either auth was not reached or it saved but did not revoke
/// sessions; both calls are idempotent, so the caller just repeats them.
fn retry(e: tonic::Status) -> ApiError {
    if e.code() == tonic::Code::Unavailable {
        ApiError::unavailable(
            "service temporarily unavailable, repeat the request; the operation is safe to repeat",
        )
    } else {
        conflict_aware(e)
    }
}

/// `FAILED_PRECONDITION` (last admin) is a 409 `conflict` here.
fn conflict_aware(e: tonic::Status) -> ApiError {
    if e.code() == tonic::Code::FailedPrecondition {
        ApiError::conflict(e.message().to_owned())
    } else {
        e.into()
    }
}

fn user_id(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| ApiError::invalid("user id is not a valid UUID"))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct UsersQuery {
    /// Case-insensitive substring of the email.
    query: Option<String>,
    /// `user` or `admin`; every role when omitted.
    role: Option<String>,
    /// Page size, 1 to 10; 10 when omitted.
    limit: Option<i64>,
    /// Users to skip.
    offset: Option<i64>,
}

/// One page of users, oldest first, with their export counts.
#[utoipa::path(
    get, path = "/users", tag = "admin",
    security(("bearer_auth" = [])),
    params(UsersQuery),
    responses(
        (status = 200, description = "Users", body = UsersPageDto),
        (status = 400, description = "Unknown role, bad page or query under 3 characters", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 403, description = "Admin role required", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn list_users(
    AdminOnly(a): AdminOnly,
    State(s): State<AppState>,
    Query(q): Query<UsersQuery>,
) -> Result<Json<UsersPageDto>, ApiError> {
    let query = search(q.query.as_deref())?;
    let p = page(q.limit, q.offset)?;
    let req = a.request(ListUsersRequest {
        query,
        role: q.role.unwrap_or_default(),
        // Validated to 1..=10, so it fits.
        limit: i32::try_from(p.limit()).unwrap_or(10),
        offset: i32::try_from(p.offset()).unwrap_or(i32::MAX),
    });
    let resp = s.clients.auth.clone().list_users(req).await?.into_inner();
    let mut items: Vec<UserDto> = resp.users.into_iter().map(UserDto::from).collect();
    fill_counts(&s, &a, &mut items).await;
    Ok(Json(UsersPageDto {
        items,
        total: resp.total,
    }))
}

/// Download counts of the page; on any `downloads` error they stay `null`.
async fn fill_counts(s: &AppState, a: &Authed, items: &mut [UserDto]) {
    if items.is_empty() {
        return;
    }
    let req = a.request(CountByUsersRequest {
        user_ids: items.iter().map(|u| u.id.clone()).collect(),
    });
    match s.clients.downloads.clone().count_by_users(req).await {
        Ok(r) => {
            let counts: HashMap<String, i64> = r
                .into_inner()
                .counts
                .into_iter()
                .map(|c| (c.user_id, c.count))
                .collect();
            for u in items {
                u.downloads_count = counts.get(&u.id).copied();
            }
        }
        Err(e) => tracing::warn!(error = %e, "download counts are unavailable"),
    }
}

/// Create an account with the given role and password.
#[utoipa::path(
    post, path = "/users", tag = "admin",
    security(("bearer_auth" = [])),
    request_body = CreateUserBody,
    responses(
        (status = 201, description = "Created", body = UserDto),
        (
            status = 400,
            description = "Malformed email, weak password or unknown role",
            body = ErrorBody
        ),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 403, description = "Admin role required", body = ErrorBody),
        (status = 409, description = "Email already taken", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn create_user(
    AdminOnly(a): AdminOnly,
    State(s): State<AppState>,
    JsonBody(b): JsonBody<CreateUserBody>,
) -> Result<(StatusCode, Json<UserDto>), ApiError> {
    let req = a.request(CreateUserRequest {
        email: b.email,
        password: b.password,
        role: b.role,
    });
    let u = s.clients.auth.clone().create_user(req).await?.into_inner();
    Ok((StatusCode::CREATED, Json(u.into())))
}

/// Set a new password; all sessions of the user end. Idempotent: on 503 repeat the call.
#[utoipa::path(
    post, path = "/users/{id}/reset-password", tag = "admin",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "User UUID")),
    request_body = ResetPasswordBody,
    responses(
        (status = 204, description = "Password changed, sessions ended"),
        (status = 400, description = "Weak password or malformed id", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 403, description = "Admin role required", body = ErrorBody),
        (status = 404, description = "No such user", body = ErrorBody),
        (status = 409, description = "Conflict", body = ErrorBody),
        (
            status = 503,
            description = "Upstream unavailable or sessions not revoked; repeat the request",
            body = ErrorBody
        )
    )
)]
async fn reset_password(
    AdminOnly(a): AdminOnly,
    State(s): State<AppState>,
    Path(id): Path<String>,
    JsonBody(b): JsonBody<ResetPasswordBody>,
) -> Result<StatusCode, ApiError> {
    let id = user_id(&id)?;
    let req = a.request(ResetPasswordRequest {
        user_id: id.to_string(),
        new_password: b.new_password,
    });
    s.clients
        .auth
        .clone()
        .reset_password(req)
        .await
        .map_err(retry)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Enable or disable a user; disabling ends all their sessions. Idempotent:
/// on 503 repeat the call. An admin cannot disable themselves, nor the last active admin.
#[utoipa::path(
    post, path = "/users/{id}/active", tag = "admin",
    security(("bearer_auth" = [])),
    params(("id" = String, Path, description = "User UUID")),
    request_body = ActiveBody,
    responses(
        (status = 200, description = "Updated user", body = UserDto),
        (status = 400, description = "Malformed id", body = ErrorBody),
        (status = 401, description = "Missing or invalid token", body = ErrorBody),
        (status = 403, description = "Admin role required", body = ErrorBody),
        (status = 404, description = "No such user", body = ErrorBody),
        (status = 409, description = "Self-disable or last active admin", body = ErrorBody),
        (
            status = 503,
            description = "Upstream unavailable or sessions not revoked; repeat the request",
            body = ErrorBody
        )
    )
)]
async fn set_active(
    AdminOnly(a): AdminOnly,
    State(s): State<AppState>,
    Path(id): Path<String>,
    JsonBody(b): JsonBody<ActiveBody>,
) -> Result<Json<UserDto>, ApiError> {
    let id = user_id(&id)?;
    if !b.active && id == a.user_id {
        return Err(ApiError::conflict(
            "an admin cannot disable their own account",
        ));
    }
    let req = a.request(SetActiveRequest {
        user_id: id.to_string(),
        active: b.active,
    });
    let u = s
        .clients
        .auth
        .clone()
        .set_active(req)
        .await
        .map_err(retry)?
        .into_inner();
    Ok(Json(u.into()))
}
