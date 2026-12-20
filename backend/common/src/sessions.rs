//! Redis key of a session, shared by `auth` (writes) and `gateway` (checks).

/// Key of the session hash; its existence means the session is alive.
#[must_use]
pub fn sess_key(sid: &str) -> String {
    format!("sess:{sid}")
}
