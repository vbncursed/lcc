//! `/api/v1/auth/*`. The refresh token lives only in an `HttpOnly` cookie.

use std::net::{IpAddr, SocketAddr};

use axum::{
    Extension, Json,
    extract::{ConnectInfo, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{AppendHeaders, IntoResponse, Response},
};
use proto::auth::v1::{Credentials, LogoutRequest, RefreshRequest, TokenPair};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    app::AppState,
    auth::SignedOnly,
    dto::{CredentialsBody, TokenPairDto},
    errors::{ApiError, ErrorBody},
    extract::JsonBody,
    request_id::RequestId,
    sessions::refresh_from_cookie,
};

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(login))
        .routes(routes!(refresh))
        .routes(routes!(logout))
}

fn cookie(v: &str) -> Result<HeaderValue, ApiError> {
    HeaderValue::from_str(v).map_err(|_| ApiError::internal("invalid Set-Cookie value"))
}

/// Body with the access token, and the refresh token as a cookie.
fn pair_response(s: &AppState, mut p: TokenPair) -> Result<impl IntoResponse + use<>, ApiError> {
    let refresh = std::mem::take(&mut p.refresh_token);
    let set = cookie(&s.cookie.header(Some(&refresh)))?;
    Ok((
        AppendHeaders([(header::SET_COOKIE, set)]),
        Json(TokenPairDto::from(p)),
    ))
}

/// Address of the caller, for login throttling.
///
/// nginx sets `X-Real-IP` to the address it saw. That header is believed only
/// when the TCP peer is on a private or loopback network (our own reverse
/// proxy); a peer from the open internet is used as is, so it cannot lie.
fn client_ip(headers: &HeaderMap, peer: Option<SocketAddr>) -> Option<IpAddr> {
    let peer = peer?.ip();
    let internal = match peer {
        IpAddr::V4(a) => a.is_private() || a.is_loopback() || a.is_link_local(),
        IpAddr::V6(a) => a.is_loopback() || a.is_unique_local(),
    };
    let real = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse().ok());
    Some(if internal { real.unwrap_or(peer) } else { peer })
}

/// Log in with email and password.
#[utoipa::path(
    post, path = "/login", tag = "auth",
    request_body = CredentialsBody,
    responses(
        (
            status = 200,
            description = "Access token; `refresh_token` cookie set",
            body = TokenPairDto
        ),
        (status = 400, description = "Malformed request", body = ErrorBody),
        (status = 401, description = "Wrong email or password", body = ErrorBody),
        (
            status = 429,
            description = "Too many failed attempts; see `Retry-After` (seconds)",
            body = ErrorBody
        ),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
// why: five axum extractors, the framework fixes the shape
#[allow(clippy::too_many_arguments)]
async fn login(
    State(s): State<AppState>,
    rid: RequestId,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    JsonBody(b): JsonBody<CredentialsBody>,
) -> Result<impl IntoResponse, ApiError> {
    let mut req = rid.request(Credentials {
        email: b.email,
        password: b.password,
    });
    if let Some(v) = client_ip(&headers, peer.map(|Extension(ConnectInfo(a))| a))
        .and_then(|ip| ip.to_string().parse().ok())
    {
        req.metadata_mut().insert(common::meta::CLIENT_IP, v);
    }
    let p = s.clients.auth.clone().login(req).await?.into_inner();
    pair_response(&s, p)
}

/// Exchange the `refresh_token` cookie (single use) for a new access token and cookie.
#[utoipa::path(
    post, path = "/refresh", tag = "auth",
    responses(
        (
            status = 200,
            description = "Access token; new `refresh_token` cookie set",
            body = TokenPairDto
        ),
        (
            status = 401,
            description = "Missing, unknown, expired or used refresh cookie",
            body = ErrorBody
        ),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn refresh(
    State(s): State<AppState>,
    rid: RequestId,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    match exchange(&s, &rid, &headers).await {
        Ok(p) => Ok(pair_response(&s, p)?.into_response()),
        // A dead cookie must not stay in the browser and be replayed.
        Err(e) => clear_cookie_on_401(&s, e),
    }
}

/// A rejected 401 also clears the cookie; other errors pass through.
fn clear_cookie_on_401(s: &AppState, e: ApiError) -> Result<Response, ApiError> {
    if e.status() != StatusCode::UNAUTHORIZED {
        return Err(e);
    }
    Ok((
        AppendHeaders([(header::SET_COOKIE, cookie(&s.cookie.header(None))?)]),
        e,
    )
        .into_response())
}

async fn exchange(
    s: &AppState,
    rid: &RequestId,
    headers: &HeaderMap,
) -> Result<TokenPair, ApiError> {
    let token = headers
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(refresh_from_cookie)
        .ok_or_else(|| ApiError::unauthenticated("missing refresh token"))?;
    let req = rid.request(RefreshRequest {
        refresh_token: token.to_owned(),
    });
    Ok(s.clients.auth.clone().refresh(req).await?.into_inner())
}

/// End the session of the presented access token and clear the cookie.
/// Idempotent: a token whose session is already gone still gets 204.
#[utoipa::path(
    post, path = "/logout", tag = "auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 204, description = "Session ended; cookie cleared"),
        (status = 401, description = "Missing or invalid access token", body = ErrorBody),
        (status = 503, description = "Upstream unavailable", body = ErrorBody)
    )
)]
async fn logout(
    State(s): State<AppState>,
    signed: Result<SignedOnly, ApiError>,
) -> Result<Response, ApiError> {
    let end = async {
        let SignedOnly(a) = signed?;
        let req = a.request(LogoutRequest {
            session_id: a.sid.clone(),
        });
        s.clients.auth.clone().logout(req).await?;
        Ok::<_, ApiError>(())
    };
    match end.await {
        Ok(()) => Ok((
            StatusCode::NO_CONTENT,
            AppendHeaders([(header::SET_COOKIE, cookie(&s.cookie.header(None))?)]),
        )
            .into_response()),
        Err(e) => clear_cookie_on_401(&s, e),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ip(headers: &[(&'static str, &str)], peer: &str) -> Option<String> {
        let mut h = HeaderMap::new();
        for (k, v) in headers {
            h.insert(
                *k,
                HeaderValue::from_str(v).unwrap_or(HeaderValue::from_static("")),
            );
        }
        client_ip(&h, Some(SocketAddr::new(peer.parse().unwrap(), 1234))).map(|a| a.to_string())
    }

    #[test]
    fn real_ip_is_believed_only_from_an_internal_proxy() {
        let spoof = [("x-real-ip", "198.51.100.9")];
        assert_eq!(ip(&spoof, "172.18.0.5").as_deref(), Some("198.51.100.9"));
        assert_eq!(ip(&spoof, "203.0.113.1").as_deref(), Some("203.0.113.1"));
        assert_eq!(ip(&[], "172.18.0.5").as_deref(), Some("172.18.0.5"));
        assert_eq!(
            ip(&[("x-real-ip", "garbage")], "10.0.0.2").as_deref(),
            Some("10.0.0.2")
        );
        assert_eq!(client_ip(&HeaderMap::new(), None), None);
    }
}
