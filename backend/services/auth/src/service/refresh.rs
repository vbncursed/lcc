//! Exchanging a refresh token: which presented tokens may be traded for a new pair.

use uuid::Uuid;

use super::AuthGrpc;
use crate::{
    error::AuthError,
    sessions::{REPLAY_GRACE_SECS, Refresh},
};

impl AuthGrpc {
    /// The session and user a presented refresh token may be exchanged for. A token that was
    /// already used is refused; used long after its first use, it is treated as copied and the
    /// whole session ends.
    pub(super) async fn live_refresh(&self, old_hash: &str) -> Result<(String, Uuid), AuthError> {
        match self.sessions.lookup_refresh(old_hash).await? {
            Refresh::Live { sid, user_id } => Ok((sid, user_id)),
            Refresh::Replayed { sid, age_secs } => {
                // Soon after the first use: a double submit. Later: the token was copied.
                if age_secs > REPLAY_GRACE_SECS {
                    self.sessions.logout(&sid).await?;
                }
                Err(AuthError::InvalidRefreshToken)
            }
            Refresh::Unknown => Err(AuthError::InvalidRefreshToken),
        }
    }
}
