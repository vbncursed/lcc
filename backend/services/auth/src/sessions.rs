//! Redis sessions: `sess:{sid}` hash, `refresh:{sha256}` -> sid, `used:{sha256}` -> sid
//! (short-lived replay marker), `usess:{uid}` sorted set of sids by creation time.
//!
//! Every multi-key change is one Lua script, so it is atomic. Lua builds some
//! key names itself; that is fine for a single Redis node (not for Cluster).

use std::time::Duration;

use redis::{
    Script,
    aio::{ConnectionManager, ConnectionManagerConfig},
};
use uuid::Uuid;

use crate::error::AuthError;

/// Lua helpers, prepended to every script that touches a `usess:` index.
///
/// `upgrade` turns a legacy SET index (sids only) into the current ZSET
/// (score = creation time in ms) the first time any script meets it, so old
/// sessions stay visible to eviction and revocation. `evict` kills one session.
const PRELUDE: &str = r"
local function upgrade(k)
  if redis.call('TYPE', k)['ok'] ~= 'set' then return end
  local ttl = redis.call('PTTL', k)
  local sids = redis.call('SMEMBERS', k)
  redis.call('DEL', k)
  for _, m in ipairs(sids) do
    local c = redis.call('HGET', 'sess:' .. m, 'created')
    if c then redis.call('ZADD', k, tonumber(c) * 1000, m) end
  end
  if ttl > 0 then redis.call('PEXPIRE', k, ttl) end
end
local function evict(sid)
  local rt = redis.call('HGET', 'sess:' .. sid, 'rt')
  if rt then redis.call('DEL', 'refresh:' .. rt) end
  redis.call('DEL', 'sess:' .. sid)
end
";

/// Creates a session with its first refresh token, keeping at most `cap` per
/// user: dead sids are pruned, then the oldest sessions are evicted (O(cap)).
/// KEYS: sess, refresh, usess. ARGV: sid, uid, role, now, ttl, refresh hash, now ms, cap.
const CREATE: &str = r"
upgrade(KEYS[3])
redis.call('HSET', KEYS[1], 'uid', ARGV[2], 'role', ARGV[3], 'created', ARGV[4], 'rt', ARGV[6])
redis.call('EXPIRE', KEYS[1], ARGV[5])
redis.call('SET', KEYS[2], ARGV[1], 'EX', ARGV[5])
for _, m in ipairs(redis.call('ZRANGE', KEYS[3], 0, -1)) do
  if redis.call('EXISTS', 'sess:' .. m) == 0 then redis.call('ZREM', KEYS[3], m) end
end
redis.call('ZADD', KEYS[3], ARGV[7], ARGV[1])
while redis.call('ZCARD', KEYS[3]) > tonumber(ARGV[8]) do
  evict(redis.call('ZPOPMIN', KEYS[3])[1])
end
redis.call('EXPIRE', KEYS[3], ARGV[5])
return 1";

/// Reads a refresh token without consuming it.
/// KEYS: refresh, used. ARGV: used-marker ttl.
/// Returns {'live', sid, uid}, {'used', sid, age in seconds} or {'none'}.
const LOOKUP: &str = r"
local sid = redis.call('GET', KEYS[1])
if sid then
  local uid = redis.call('HGET', 'sess:' .. sid, 'uid')
  if uid then return {'live', sid, uid} end
  return {'none'}
end
local used = redis.call('GET', KEYS[2])
if used then
  return {'used', used, tostring(tonumber(ARGV[1]) - redis.call('TTL', KEYS[2]))}
end
return {'none'}";

/// Single-use exchange: consumes the old refresh token (leaving a `used:`
/// marker), then moves a live session to the new one and extends it. A session
/// older than the absolute limit is deleted instead. 0 if the token was already
/// consumed, the session is gone, or it is too old.
/// KEYS: sess, new refresh, usess, old refresh, used marker.
/// ARGV: sid, role, ttl, new hash, now, max age, marker ttl.
const ROTATE: &str = r"
if redis.call('GET', KEYS[4]) ~= ARGV[1] then return 0 end
redis.call('DEL', KEYS[4])
redis.call('SET', KEYS[5], ARGV[1], 'EX', ARGV[7])
if redis.call('EXISTS', KEYS[1]) == 0 then return 0 end
local created = tonumber(redis.call('HGET', KEYS[1], 'created'))
if created and tonumber(ARGV[5]) - created > tonumber(ARGV[6]) then
  upgrade(KEYS[3])
  evict(ARGV[1])
  redis.call('ZREM', KEYS[3], ARGV[1])
  return 0
end
redis.call('HSET', KEYS[1], 'role', ARGV[2], 'rt', ARGV[4])
redis.call('EXPIRE', KEYS[1], ARGV[3])
redis.call('SET', KEYS[2], ARGV[1], 'EX', ARGV[3])
redis.call('EXPIRE', KEYS[3], ARGV[3])
return 1";

/// Kills one session. KEYS: sess. ARGV: sid.
const LOGOUT: &str = r"
local uid = redis.call('HGET', KEYS[1], 'uid')
evict(ARGV[1])
if uid then
  upgrade('usess:' .. uid)
  redis.call('ZREM', 'usess:' .. uid, ARGV[1])
end
return 1";

/// Kills every session of a user. KEYS: usess.
const REVOKE_USER: &str = r"
upgrade(KEYS[1])
for _, sid in ipairs(redis.call('ZRANGE', KEYS[1], 0, -1)) do evict(sid) end
redis.call('DEL', KEYS[1])
return 1";

/// Live sessions allowed per user; the next login evicts the oldest (ruling).
pub const MAX_SESSIONS_PER_USER: u64 = 10;
/// A session cannot be refreshed once it is older than this, however
/// often it was used: 30 days (ruling).
pub const MAX_SESSION_AGE_SECS: u64 = 30 * 86_400;
/// How long a used refresh token is remembered, to recognise a replay (ruling).
pub const USED_MARKER_TTL_SECS: u64 = 60;
/// A replay this soon after the first use is a double submit, not theft (ruling).
pub const REPLAY_GRACE_SECS: u64 = 5;

/// What a presented refresh token turned out to be.
#[derive(Debug, PartialEq, Eq)]
pub enum Refresh {
    /// Valid and unused.
    Live { sid: String, user_id: Uuid },
    /// Already exchanged `age_secs` ago.
    Replayed { sid: String, age_secs: u64 },
    /// Unknown, expired or its session is gone.
    Unknown,
}

/// Reads the reply of [`LOOKUP`]. Only the explicit `{'none'}` marker means "unknown token";
/// any other shape (an empty or nil reply included) is a store error, so a misbehaving
/// Redis answers 503 instead of logging the user out with a 401.
fn parse_lookup(parts: &[String]) -> Result<Refresh, AuthError> {
    match parts {
        [kind, sid, uid] if kind == "live" => {
            let user_id = Uuid::parse_str(uid)
                .map_err(|_| AuthError::Reply(format!("live reply with user id {uid:?}")))?;
            Ok(Refresh::Live {
                sid: sid.clone(),
                user_id,
            })
        }
        [kind, sid, age] if kind == "used" => Ok(Refresh::Replayed {
            sid: sid.clone(),
            // An age that does not parse counts as "old": the token is treated as copied.
            age_secs: age.parse().unwrap_or(u64::MAX),
        }),
        [kind] if kind == "none" => Ok(Refresh::Unknown),
        _ => Err(AuthError::Reply(format!(
            "lookup reply of {} parts",
            parts.len()
        ))),
    }
}

/// Compiles `body` behind the shared Lua helpers.
fn script(body: &str) -> Script {
    Script::new(&format!("{PRELUDE}{body}"))
}

/// Arguments of [`Sessions::rotate`].
#[derive(Debug, Clone, Copy)]
pub struct Rotation<'a> {
    pub sid: &'a str,
    pub user_id: Uuid,
    pub role: &'a str,
    pub old_hash: &'a str,
    pub new_hash: &'a str,
}

/// Session store over a reconnecting Redis connection.
#[derive(Clone)]
pub struct Sessions {
    conn: ConnectionManager,
    ttl_secs: u64,
}

common::opaque_debug!(Sessions);

impl Sessions {
    /// Connects; `ttl_secs` is the refresh (session) lifetime.
    ///
    /// # Errors
    /// [`AuthError::Redis`] if the first connection fails.
    pub async fn connect(url: &str, ttl_secs: u64) -> Result<Self, AuthError> {
        let cfg = ConnectionManagerConfig::new()
            .set_number_of_retries(1)
            .set_connection_timeout(Some(Duration::from_secs(2)))
            .set_response_timeout(Some(Duration::from_secs(2)));
        let conn = ConnectionManager::new_with_config(redis::Client::open(url)?, cfg).await?;
        Ok(Self { conn, ttl_secs })
    }

    /// Login throttle over the same Redis connection.
    #[must_use]
    pub fn throttle(&self, limits: crate::throttle::Limits) -> crate::throttle::Throttle {
        crate::throttle::Throttle::new(self.conn.clone(), limits)
    }

    /// Opens a session holding `refresh_hash`; returns its id.
    ///
    /// # Errors
    /// [`AuthError::Redis`] if Redis fails.
    pub async fn create(
        &self,
        user_id: Uuid,
        role: &str,
        refresh_hash: &str,
    ) -> Result<String, AuthError> {
        let sid = Uuid::new_v4().to_string();
        let now = chrono::Utc::now();
        script(CREATE)
            .key(common::sessions::sess_key(&sid))
            .key(refresh_key(refresh_hash))
            .key(usess_key(user_id))
            .arg(&sid)
            .arg(user_id.to_string())
            .arg(role)
            .arg(now.timestamp())
            .arg(self.ttl_secs)
            .arg(refresh_hash)
            .arg(now.timestamp_millis())
            .arg(MAX_SESSIONS_PER_USER)
            .invoke_async::<i64>(&mut self.conn.clone())
            .await?;
        Ok(sid)
    }

    /// Looks a refresh token up without consuming it.
    ///
    /// # Errors
    /// [`AuthError::Redis`] if Redis fails.
    pub async fn lookup_refresh(&self, refresh_hash: &str) -> Result<Refresh, AuthError> {
        let parts: Vec<String> = Script::new(LOOKUP)
            .key(refresh_key(refresh_hash))
            .key(used_key(refresh_hash))
            .arg(USED_MARKER_TTL_SECS)
            .invoke_async(&mut self.conn.clone())
            .await?;
        parse_lookup(&parts)
    }

    /// Exchanges `old_hash` for `new_hash` and extends the session; `false` if
    /// the token was consumed meanwhile, the session was killed, or it is too old.
    ///
    /// # Errors
    /// [`AuthError::Redis`] if Redis fails.
    pub async fn rotate(&self, r: &Rotation<'_>) -> Result<bool, AuthError> {
        let Rotation {
            sid,
            user_id,
            role,
            old_hash,
            new_hash,
        } = *r;
        let done: i64 = script(ROTATE)
            .key(common::sessions::sess_key(sid))
            .key(refresh_key(new_hash))
            .key(usess_key(user_id))
            .key(refresh_key(old_hash))
            .key(used_key(old_hash))
            .arg(sid)
            .arg(role)
            .arg(self.ttl_secs)
            .arg(new_hash)
            .arg(chrono::Utc::now().timestamp())
            .arg(MAX_SESSION_AGE_SECS)
            .arg(USED_MARKER_TTL_SECS)
            .invoke_async(&mut self.conn.clone())
            .await?;
        Ok(done == 1)
    }

    /// Kills one session and its refresh token (idempotent).
    ///
    /// # Errors
    /// [`AuthError::Redis`] if Redis fails.
    pub async fn logout(&self, sid: &str) -> Result<(), AuthError> {
        script(LOGOUT)
            .key(common::sessions::sess_key(sid))
            .arg(sid)
            .invoke_async::<i64>(&mut self.conn.clone())
            .await?;
        Ok(())
    }

    /// Kills every session of a user.
    ///
    /// # Errors
    /// [`AuthError::Redis`] if Redis fails.
    pub async fn revoke_user(&self, user_id: Uuid) -> Result<(), AuthError> {
        script(REVOKE_USER)
            .key(usess_key(user_id))
            .invoke_async::<i64>(&mut self.conn.clone())
            .await?;
        Ok(())
    }
}

fn refresh_key(hash: &str) -> String {
    format!("refresh:{hash}")
}

fn used_key(hash: &str) -> String {
    format!("used:{hash}")
}

fn usess_key(user_id: Uuid) -> String {
    format!("usess:{user_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strs(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|p| (*p).to_owned()).collect()
    }

    const UID: &str = "6f1c2b0e-1d6c-4d8e-9a54-3a2f6d7b8c90";

    #[test]
    fn a_live_reply_names_the_session_and_user() {
        let got = parse_lookup(&strs(&["live", "sid1", UID])).expect("live reply parses");
        assert_eq!(
            got,
            Refresh::Live {
                sid: "sid1".into(),
                user_id: Uuid::parse_str(UID).expect("valid test uuid")
            }
        );
    }

    #[test]
    fn a_used_reply_carries_the_age() {
        let got = parse_lookup(&strs(&["used", "sid1", "7"])).expect("used reply parses");
        assert_eq!(
            got,
            Refresh::Replayed {
                sid: "sid1".into(),
                age_secs: 7
            }
        );
    }

    #[test]
    fn only_the_explicit_none_marker_means_unknown_token() {
        assert_eq!(
            parse_lookup(&strs(&["none"])).expect("none marker parses"),
            Refresh::Unknown
        );
    }

    #[test]
    fn an_empty_or_nil_reply_is_a_store_error_not_an_unknown_token() {
        // redis turns a nil reply into an empty vector; that must not log the user out.
        assert!(matches!(parse_lookup(&[]), Err(AuthError::Reply(_))));
    }

    #[test]
    fn any_other_shape_is_a_store_error() {
        for odd in [
            &["weird"][..],
            &["live", "sid1"],
            &["live", "sid1", UID, "extra"],
            &["used"],
        ] {
            assert!(
                matches!(parse_lookup(&strs(odd)), Err(AuthError::Reply(_))),
                "{odd:?}"
            );
        }
    }

    #[test]
    fn a_live_reply_with_a_corrupt_user_id_is_a_store_error() {
        let got = parse_lookup(&strs(&["live", "sid1", "not-a-uuid"]));
        assert!(matches!(got, Err(AuthError::Reply(_))));
    }
}
