//! Session liveness check and refresh-cookie settings.

use redis::{
    AsyncCommands,
    aio::{ConnectionManager, ConnectionManagerConfig},
};
use std::time::Duration;

use crate::errors::ApiError;

/// Whether a session is still alive. Errors mean "cannot tell": callers fail closed.
#[tonic::async_trait]
pub trait SessionCheck: Send + Sync {
    /// # Errors
    /// 503 if the store cannot be reached.
    async fn exists(&self, sid: &str) -> Result<bool, ApiError>;
}

/// Checks `sess:{sid}` in Redis.
#[derive(Clone)]
pub struct RedisSessions(ConnectionManager);

impl RedisSessions {
    /// # Errors
    /// Redis error if the first connection fails.
    pub async fn connect(url: &str) -> Result<Self, redis::RedisError> {
        let cfg = ConnectionManagerConfig::new()
            .set_number_of_retries(1)
            .set_connection_timeout(Some(Duration::from_secs(2)))
            .set_response_timeout(Some(Duration::from_secs(2)));
        Ok(Self(
            ConnectionManager::new_with_config(redis::Client::open(url)?, cfg).await?,
        ))
    }
}

#[tonic::async_trait]
impl SessionCheck for RedisSessions {
    async fn exists(&self, sid: &str) -> Result<bool, ApiError> {
        self.0
            .clone()
            .exists(common::sessions::sess_key(sid))
            .await
            .map_err(|e| {
                tracing::error!(error = %e, "session store unavailable");
                ApiError::unavailable("service temporarily unavailable")
            })
    }
}

/// Refresh cookie settings.
#[derive(Clone, Copy, Debug)]
pub struct CookieCfg {
    /// `Max-Age`, equal to the session lifetime (`REFRESH_TTL_SECS`).
    pub max_age_secs: u64,
    /// Adds `Secure` (everything but local plain-HTTP development).
    pub secure: bool,
}

const NAME: &str = "refresh_token";

impl CookieCfg {
    /// `Set-Cookie` value carrying `token`; `None` clears the cookie.
    #[must_use]
    pub fn header(&self, token: Option<&str>) -> String {
        let (value, age) = match token {
            Some(t) => (t, self.max_age_secs),
            None => ("", 0),
        };
        let secure = if self.secure { "; Secure" } else { "" };
        format!(
            "{NAME}={value}; HttpOnly; SameSite=Strict; Path=/api/v1/auth; Max-Age={age}{secure}"
        )
    }
}

/// The refresh token from a `Cookie` request header.
#[must_use]
pub fn refresh_from_cookie(header: &str) -> Option<&str> {
    header
        .split(';')
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| *k == NAME)
        .map(|(_, v)| v)
        .filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_attributes_and_parsing() {
        let c = CookieCfg {
            max_age_secs: 604_800,
            secure: true,
        };
        assert_eq!(
            c.header(Some("abc")),
            "refresh_token=abc; HttpOnly; SameSite=Strict; Path=/api/v1/auth; Max-Age=604800; \
            Secure"
        );
        let plain = CookieCfg { secure: false, ..c };
        assert!(plain.header(None).ends_with("Max-Age=0"));
        assert_eq!(
            refresh_from_cookie("a=1; refresh_token=xyz; b=2"),
            Some("xyz")
        );
        assert_eq!(refresh_from_cookie("refresh_token="), None);
        assert_eq!(refresh_from_cookie("x_refresh_token=1"), None);
    }
}
