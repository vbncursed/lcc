//! Access-token verification and the public-key holder.

use std::{
    sync::{Arc, PoisonError, RwLock},
    time::Duration,
};

use axum::{extract::FromRequestParts, http::request::Parts};
use common::meta::USER_ID;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use proto::auth::v1::auth_service_client::AuthServiceClient;
use serde::Deserialize;
use tonic::{metadata::MetadataValue, transport::Channel};
use uuid::Uuid;

use crate::{app::AppState, errors::ApiError, request_id::RequestId};

/// The only accepted JWT algorithm.
pub const ALGORITHM: &str = "EdDSA";

/// Shared holder of the token-verification key; empty until fetched.
#[derive(Clone, Default)]
pub struct Keys(Arc<RwLock<Option<DecodingKey>>>);

impl Keys {
    /// No key yet: protected routes answer 503 and `/ready` is false.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// A holder that already has a key.
    #[must_use]
    pub fn with_key(key: DecodingKey) -> Self {
        Self(Arc::new(RwLock::new(Some(key))))
    }

    /// Stores the key.
    pub fn set(&self, key: DecodingKey) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Some(key);
    }

    /// The key, if loaded.
    #[must_use]
    pub fn get(&self) -> Option<DecodingKey> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether a key is loaded.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }
}

/// Caller role from the signed token; any other value is rejected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    User,
    Admin,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    /// Tokens issued before roles existed carry none: treated as `user`.
    #[serde(default)]
    role: Role,
    /// Session id; tokens without one are rejected.
    sid: String,
    /// Absent in tokens issued before the claim existed.
    #[serde(default)]
    email: String,
}

/// Verified token contents.
#[derive(Debug, PartialEq, Eq)]
pub struct Verified {
    pub user_id: Uuid,
    pub role: Role,
    pub sid: String,
    pub email: String,
}

/// Verifies `token` (`EdDSA` only, `exp`, `sub` and `sid` required, no leeway,
/// known role only).
///
/// # Errors
/// 401 for any invalid token.
pub fn verify(token: &str, key: &DecodingKey) -> Result<Verified, ApiError> {
    verify_with(token, key, true)
}

/// [`verify`], optionally accepting an expired token (signature still checked).
fn verify_with(token: &str, key: &DecodingKey, check_exp: bool) -> Result<Verified, ApiError> {
    let mut validation = Validation::new(Algorithm::EdDSA);
    validation.leeway = 0;
    validation.validate_exp = check_exp;
    validation.set_required_spec_claims(&["exp", "sub"]);
    let claims = jsonwebtoken::decode::<Claims>(token, key, &validation)
        .map_err(|_| ApiError::unauthenticated("invalid or expired token"))?
        .claims;
    let id = Uuid::parse_str(&claims.sub)
        .map_err(|_| ApiError::unauthenticated("invalid token subject"))?;
    Ok(Verified {
        user_id: id,
        role: claims.role,
        sid: claims.sid,
        email: claims.email,
    })
}

/// Extractor for protected routes: a verified caller.
///
/// Every protected handler takes this as its first argument.
pub struct Authed {
    /// Id from the token `sub` claim; never taken from a client header.
    pub user_id: Uuid,
    /// Role from the token `role` claim (`user` when absent).
    pub role: Role,
    /// Session id from the token `sid` claim.
    pub sid: String,
    /// Email from the token `email` claim (empty for old tokens).
    pub email: String,
    request_id: RequestId,
}

impl Authed {
    /// Wraps `msg` in a gRPC request with request id and user id metadata.
    pub fn request<T>(&self, msg: T) -> tonic::Request<T> {
        let mut req = self.request_id.request(msg);
        if let Ok(v) = MetadataValue::try_from(self.user_id.to_string().as_str()) {
            req.metadata_mut().insert(USER_ID, v);
        }
        req
    }
}

fn bearer(parts: &Parts) -> Option<&str> {
    let h = parts.headers.get("authorization")?.to_str().ok()?;
    let (scheme, token) = h.split_once(' ')?;
    (scheme.eq_ignore_ascii_case("bearer") && !token.trim().is_empty()).then(|| token.trim())
}

impl FromRequestParts<AppState> for Authed {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let a = signed(parts, state, true).await?;
        if !state.sessions.exists(&a.sid).await? {
            return Err(ApiError::unauthenticated("session ended"));
        }
        Ok(a)
    }
}

/// Extractor for admin routes: [`Authed`] with the `admin` role (403 otherwise).
pub struct AdminOnly(pub Authed);

impl FromRequestParts<AppState> for AdminOnly {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let a = Authed::from_request_parts(parts, state).await?;
        if a.role == Role::Admin {
            Ok(Self(a))
        } else {
            Err(ApiError::forbidden("admin role required"))
        }
    }
}

/// A validly signed token, possibly expired, whose session may already be gone;
/// only for logout, which must stay idempotent (it can only end its own session).
pub struct SignedOnly(pub Authed);

impl FromRequestParts<AppState> for SignedOnly {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        signed(parts, state, false).await.map(Self)
    }
}

async fn signed(parts: &mut Parts, state: &AppState, check_exp: bool) -> Result<Authed, ApiError> {
    let token = bearer(parts).ok_or_else(|| ApiError::unauthenticated("missing bearer token"))?;
    let key = state
        .keys
        .get()
        .ok_or_else(|| ApiError::unavailable("token verification key not loaded yet"))?;
    let v = verify_with(token, &key, check_exp)?;
    let request_id = RequestId::from_request_parts(parts, state).await?;
    Ok(Authed {
        user_id: v.user_id,
        role: v.role,
        sid: v.sid,
        email: v.email,
        request_id,
    })
}

/// The key in a `GetPublicKey` answer; an unsupported algorithm or a bad PEM is logged.
fn parse_key(k: &proto::auth::v1::PublicKey) -> Option<DecodingKey> {
    if k.algorithm != ALGORITHM {
        tracing::error!(algorithm = %k.algorithm, "unsupported key algorithm");
        return None;
    }
    DecodingKey::from_ed_pem(k.pem.as_bytes())
        .inspect_err(|e| tracing::error!(error = %e, "invalid public key"))
        .ok()
}

/// One attempt to fetch and parse the public key; failures are logged.
async fn fetch_key(auth: &mut AuthServiceClient<Channel>) -> Option<DecodingKey> {
    match auth.get_public_key(tonic::Request::new(())).await {
        Ok(resp) => parse_key(&resp.into_inner()),
        Err(e) => {
            tracing::warn!(error = %e, "cannot fetch public key yet");
            None
        }
    }
}

/// Fetches the public key from `auth` with exponential backoff and stores it.
pub async fn load_key(mut auth: AuthServiceClient<Channel>, keys: Keys) {
    let mut delay = Duration::from_millis(500);
    loop {
        if let Some(key) = fetch_key(&mut auth).await {
            keys.set(key);
            tracing::info!("public key loaded");
            return;
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(30));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use ed25519_dalek::{
        SigningKey,
        pkcs8::{EncodePrivateKey, EncodePublicKey, spki::der::pem::LineEnding},
    };
    use jsonwebtoken::{EncodingKey, Header};
    use serde_json::json;

    fn token(claims: &serde_json::Value) -> (String, DecodingKey) {
        let sk = SigningKey::from_bytes(&[5; 32]);
        let enc =
            EncodingKey::from_ed_pem(sk.to_pkcs8_pem(LineEnding::LF).unwrap().as_bytes()).unwrap();
        let pem = sk
            .verifying_key()
            .to_public_key_pem(LineEnding::LF)
            .unwrap();
        let t = jsonwebtoken::encode(&Header::new(Algorithm::EdDSA), claims, &enc).unwrap();
        (t, DecodingKey::from_ed_pem(pem.as_bytes()).unwrap())
    }

    #[test]
    fn expired_token_is_accepted_only_without_exp_check() {
        let exp = chrono::Utc::now().timestamp() - 60;
        let (t, key) = token(&json!({"sub": Uuid::new_v4().to_string(), "exp": exp, "sid": "s"}));
        assert_eq!(verify(&t, &key).unwrap_err().status(), 401);
        assert_eq!(verify_with(&t, &key, false).unwrap().sid, "s");
    }

    #[test]
    fn missing_role_claim_defaults_to_user() {
        let sub = Uuid::new_v4();
        let exp = chrono::Utc::now().timestamp() + 60;
        let (t, key) = token(&json!({"sub": sub.to_string(), "exp": exp, "sid": "s"}));
        let v = verify(&t, &key).unwrap();
        assert_eq!((v.user_id, v.role, v.sid.as_str()), (sub, Role::User, "s"));
        let (t, key) =
            token(&json!({"sub": sub.to_string(), "exp": exp, "role": "admin", "sid": "s"}));
        assert_eq!(verify(&t, &key).unwrap().role, Role::Admin);
    }

    #[test]
    fn email_claim_is_optional() {
        let sub = Uuid::new_v4().to_string();
        let exp = chrono::Utc::now().timestamp() + 60;
        let (t, key) = token(&json!({"sub": sub, "exp": exp, "sid": "s"}));
        assert_eq!(verify(&t, &key).unwrap().email, "");
        let (t, key) = token(&json!({"sub": sub, "exp": exp, "sid": "s", "email": "a@b.c"}));
        assert_eq!(verify(&t, &key).unwrap().email, "a@b.c");
    }

    #[test]
    fn unknown_role_or_missing_sid_is_401() {
        let sub = Uuid::new_v4().to_string();
        let exp = chrono::Utc::now().timestamp() + 60;
        for claims in [
            json!({"sub": sub, "exp": exp, "sid": "s", "role": "root"}),
            json!({"sub": sub, "exp": exp, "sid": "s", "role": "Admin"}),
            json!({"sub": sub, "exp": exp, "sid": "s", "role": ""}),
            json!({"sub": sub, "exp": exp, "role": "user"}),
        ] {
            let (t, key) = token(&claims);
            assert_eq!(verify(&t, &key).unwrap_err().status(), 401, "{claims}");
        }
    }
}
