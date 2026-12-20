//! Request checks and conversions used by the `AuthService` handlers.

use common::grpc::to_timestamp;
use proto::auth::v1::User;
use uuid::Uuid;

use crate::{
    error::AuthError,
    service::{MAX_EMAIL_BYTES, MAX_PASSWORD_BYTES},
    store::Account,
};

/// Client IP the gateway forwarded; anything that is not an IP is ignored.
pub(crate) fn client_ip(meta: &tonic::metadata::MetadataMap) -> Option<String> {
    let ip: std::net::IpAddr = meta
        .get(common::meta::CLIENT_IP)?
        .to_str()
        .ok()?
        .parse()
        .ok()?;
    Some(ip.to_string())
}

/// Trims the email and checks it has the shape `local@domain`.
pub(crate) fn normalize_email(raw: &str) -> Result<&str, AuthError> {
    let email = raw.trim();
    match email.split_once('@') {
        Some((local, domain))
            if !local.is_empty() && !domain.is_empty() && !domain.contains('@') =>
        {
            Ok(email)
        }
        _ => Err(AuthError::InvalidArgument("email is not a valid address")),
    }
}

/// Rejects over-long credentials before any hashing or database work.
pub(crate) fn check_lengths(email: &str, password: &str) -> Result<(), AuthError> {
    if email.len() > MAX_EMAIL_BYTES {
        return Err(AuthError::InvalidArgument(
            "email must be at most 254 bytes",
        ));
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(AuthError::InvalidArgument(
            "password must be at most 1024 bytes",
        ));
    }
    Ok(())
}

pub(crate) fn to_user(a: Account) -> User {
    User {
        id: a.id.to_string(),
        email: a.email,
        role: a.role,
        active: a.active,
        created_at: Some(to_timestamp(a.created_at)),
    }
}

pub(crate) fn check_role(role: &str) -> Result<(), AuthError> {
    if matches!(role, "user" | "admin") {
        Ok(())
    } else {
        Err(AuthError::InvalidArgument("role must be user or admin"))
    }
}

pub(crate) fn parse_user_id(raw: &str) -> Result<Uuid, AuthError> {
    Uuid::parse_str(raw).map_err(|_| AuthError::InvalidArgument("user_id is not a valid UUID"))
}
