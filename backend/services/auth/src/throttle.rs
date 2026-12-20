//! Login throttling: failed-attempt counters in Redis, per e-mail and per client IP.
//!
//! An attempt is counted *before* any hashing (one atomic `INCR`, so concurrent
//! guesses cannot slip past the check) and refunded afterwards when it succeeds.
//! Counters live in fixed windows that end by TTL, so nobody is locked out for
//! longer than one window; the admin e-mail is not special-cased.

use redis::{Script, aio::ConnectionManager};

use crate::{error::AuthError, tokens::sha256_b64};

/// Failed attempts allowed per e-mail within one window (ruling).
pub const MAX_FAILURES_PER_EMAIL: u64 = 5;
/// Failed attempts allowed per client IP within one window (ruling).
pub const MAX_FAILURES_PER_IP: u64 = 30;
/// Window length: 15 minutes (ruling).
pub const WINDOW_SECS: u64 = 900;

/// `INCR` and arm the TTL once. KEYS: counter. ARGV: window. Returns {count, ttl}.
const HIT: &str = r"
local n = redis.call('INCR', KEYS[1])
local ttl = redis.call('TTL', KEYS[1])
if ttl < 0 then redis.call('EXPIRE', KEYS[1], ARGV[1]); ttl = tonumber(ARGV[1]) end
return {n, ttl}";

/// Gives one attempt back (never below zero). KEYS: counter.
const REFUND: &str = r"
if tonumber(redis.call('GET', KEYS[1]) or '0') > 0 then redis.call('DECR', KEYS[1]) end
return 1";

/// Thresholds of the throttle.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub per_email: u64,
    pub per_ip: u64,
    pub window_secs: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            per_email: MAX_FAILURES_PER_EMAIL,
            per_ip: MAX_FAILURES_PER_IP,
            window_secs: WINDOW_SECS,
        }
    }
}

/// Counters over a shared Redis connection.
#[derive(Clone)]
pub struct Throttle {
    conn: ConnectionManager,
    limits: Limits,
}

impl std::fmt::Debug for Throttle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Throttle")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// Trim + lowercase: the counter key must not depend on how the e-mail was typed.
fn email_key(email: &str) -> String {
    // The e-mail is hashed so no address is stored in Redis.
    format!("login:e:{}", sha256_b64(&email.trim().to_lowercase()))
}

fn ip_key(ip: &str) -> String {
    format!("login:i:{ip}")
}

impl Throttle {
    pub(crate) fn new(conn: ConnectionManager, limits: Limits) -> Self {
        Self { conn, limits }
    }

    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    async fn hit(&self, key: &str) -> Result<(u64, u64), AuthError> {
        let (n, ttl): (u64, u64) = Script::new(HIT)
            .key(key)
            .arg(self.limits.window_secs)
            .invoke_async(&mut self.conn.clone())
            .await?;
        Ok((n, ttl))
    }

    /// Counts one attempt for the e-mail and the IP.
    ///
    /// # Errors
    /// [`AuthError::Throttled`] over either limit; [`AuthError::Redis`] if Redis fails.
    pub async fn attempt(&self, email: &str, ip: Option<&str>) -> Result<(), AuthError> {
        let (n, ttl) = self.hit(&email_key(email)).await?;
        let mut retry = (n > self.limits.per_email).then_some(ttl);
        if let Some(ip) = ip {
            let (n, ttl) = self.hit(&ip_key(ip)).await?;
            if n > self.limits.per_ip {
                retry = retry.max(Some(ttl));
            }
        }
        retry.map_or(Ok(()), |s| {
            Err(AuthError::Throttled {
                retry_after_secs: s.max(1),
            })
        })
    }

    /// A good login: forget the e-mail's failures, give the IP its attempt back.
    ///
    /// # Errors
    /// [`AuthError::Redis`] if Redis fails.
    pub async fn succeeded(&self, email: &str, ip: Option<&str>) -> Result<(), AuthError> {
        let mut c = self.conn.clone();
        redis::cmd("DEL")
            .arg(email_key(email))
            .query_async::<i64>(&mut c)
            .await?;
        if let Some(ip) = ip {
            Script::new(REFUND)
                .key(ip_key(ip))
                .invoke_async::<i64>(&mut c)
                .await?;
        }
        Ok(())
    }
}
