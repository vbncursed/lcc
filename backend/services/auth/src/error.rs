//! Auth errors and their mapping to gRPC statuses.

use thiserror::Error;
use tonic::Status;

/// Errors of the auth service.
#[derive(Debug, Error)]
pub enum AuthError {
    /// A request field is malformed; the message names the field.
    #[error("{0}")]
    InvalidArgument(&'static str),
    /// The page or search text of a list request is out of range.
    #[error("{0}")]
    Paging(#[from] common::paging::PagingError),
    /// The email is already registered.
    #[error("email is already registered")]
    EmailTaken,
    /// No user with the given id.
    #[error("user not found")]
    UserNotFound,
    /// The change would leave no active admin.
    #[error("cannot disable the last active admin")]
    LastAdmin,
    /// Unknown email or wrong password (deliberately indistinguishable).
    #[error("invalid email or password")]
    InvalidCredentials,
    /// Refresh token is unknown, expired or revoked.
    #[error("invalid refresh token")]
    InvalidRefreshToken,
    /// Too many failed logins for this e-mail or client IP.
    #[error("too many attempts, try again later")]
    Throttled { retry_after_secs: u64 },
    /// All hashing slots are taken and the wait limit passed.
    #[error("auth is busy, retry later")]
    Busy,
    /// Signing key is missing or malformed.
    #[error("invalid signing key: {0}")]
    SigningKey(String),
    /// Token signing or verification failure.
    #[error("token error: {0}")]
    Token(#[from] jsonwebtoken::errors::Error),
    /// Password hashing or randomness failure.
    #[error("crypto error: {0}")]
    Crypto(String),
    /// The session store answered with a reply of an unexpected shape; fail closed.
    #[error("unexpected session store reply: {0}")]
    Reply(String),
    /// Session store (Redis) failure; fail closed.
    #[error("session store error: {0}")]
    Redis(#[from] redis::RedisError),
    /// Database failure.
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// Migration failure.
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
}

fn store_unavailable(err: &AuthError) -> Status {
    tracing::error!(error = %err, "session store unavailable");
    Status::unavailable("session store unavailable")
}

fn internal(err: &AuthError) -> Status {
    tracing::error!(error = %err, "auth internal error");
    Status::internal("internal error")
}

fn throttled(err: &AuthError, retry_after_secs: u64) -> Status {
    let mut status = Status::resource_exhausted(err.to_string());
    if let Ok(v) = retry_after_secs.to_string().parse() {
        status.metadata_mut().insert(common::meta::RETRY_AFTER, v);
    }
    status
}

impl From<AuthError> for Status {
    fn from(err: AuthError) -> Self {
        match &err {
            AuthError::InvalidArgument(_) | AuthError::Paging(_) => {
                Status::invalid_argument(err.to_string())
            }
            AuthError::Busy => Status::unavailable(err.to_string()),
            AuthError::Throttled { retry_after_secs } => throttled(&err, *retry_after_secs),
            AuthError::Redis(_) | AuthError::Reply(_) => store_unavailable(&err),
            AuthError::UserNotFound => Status::not_found(err.to_string()),
            AuthError::LastAdmin => Status::failed_precondition(err.to_string()),
            AuthError::EmailTaken => Status::already_exists(err.to_string()),
            AuthError::InvalidCredentials | AuthError::InvalidRefreshToken => {
                Status::unauthenticated(err.to_string())
            }
            AuthError::SigningKey(_)
            | AuthError::Token(_)
            | AuthError::Crypto(_)
            | AuthError::Db(_)
            | AuthError::Migrate(_) => internal(&err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_maps_to_unavailable() {
        let status = Status::from(AuthError::Busy);
        assert_eq!(status.code(), tonic::Code::Unavailable);
        assert_eq!(status.message(), "auth is busy, retry later");
    }
}
