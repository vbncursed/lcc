//! Access JWTs (`EdDSA`) and opaque refresh tokens.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use ed25519_dalek::{
    SigningKey,
    pkcs8::{DecodePrivateKey, EncodePublicKey, spki::der::pem::LineEnding},
};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::AuthError;

/// Default lifetime of an access token (`ACCESS_TTL_SECS`).
pub const ACCESS_TTL_SECS: u64 = 86_400;
/// Default lifetime of a session and its refresh token (`REFRESH_TTL_SECS`).
pub const REFRESH_TTL_SECS: u64 = 604_800;
/// JWT `alg` reported by `GetPublicKey`.
pub const ALGORITHM: &str = "EdDSA";

/// Who an access token is issued to.
#[derive(Debug, Clone, Copy)]
pub struct Subject<'a> {
    pub user_id: Uuid,
    pub role: &'a str,
    pub sid: &'a str,
    pub email: &'a str,
}

/// Access-token claims.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    /// User id (UUID string).
    pub sub: String,
    pub exp: i64,
    pub iat: i64,
    /// `user` or `admin`.
    pub role: String,
    /// Session id; the gateway requires `sess:{sid}` to exist.
    pub sid: String,
    /// The user's email as stored; shown by the UI, never logged.
    pub email: String,
}

/// Signs access tokens with the service's Ed25519 key.
pub struct TokenSigner {
    encoding: EncodingKey,
    public_pem: String,
    access_ttl: Duration,
}

common::opaque_debug!(TokenSigner);

impl TokenSigner {
    /// Builds a signer from an Ed25519 private key in PKCS#8 PEM.
    ///
    /// # Errors
    /// [`AuthError::SigningKey`] if the PEM is empty or not an Ed25519 key.
    /// The key material is never included in the error.
    pub fn from_pem(private_pem: &str) -> Result<Self, AuthError> {
        let key = SigningKey::from_pkcs8_pem(private_pem).map_err(|_| {
            AuthError::SigningKey("expected an Ed25519 private key in PKCS#8 PEM".into())
        })?;
        let public_pem = key
            .verifying_key()
            .to_public_key_pem(LineEnding::LF)
            .map_err(|_| AuthError::SigningKey("cannot encode public key".into()))?;
        let encoding = EncodingKey::from_ed_pem(private_pem.as_bytes())
            .map_err(|_| AuthError::SigningKey("unusable Ed25519 private key".into()))?;
        Ok(Self {
            encoding,
            public_pem,
            access_ttl: Duration::seconds(ACCESS_TTL_SECS.cast_signed()),
        })
    }

    /// Overrides the access-token lifetime.
    #[must_use]
    pub fn with_access_ttl_secs(mut self, secs: i64) -> Self {
        self.access_ttl = Duration::seconds(secs);
        self
    }

    /// Public key (SPKI PEM) that verifies issued tokens.
    #[must_use]
    pub fn public_key_pem(&self) -> &str {
        &self.public_pem
    }

    /// Issues an access JWT and returns it with its expiry.
    ///
    /// # Errors
    /// [`AuthError::Token`] if signing fails.
    pub fn issue_access(&self, who: &Subject<'_>) -> Result<(String, DateTime<Utc>), AuthError> {
        let now = Utc::now();
        let exp = now + self.access_ttl;
        let claims = Claims {
            sub: who.user_id.to_string(),
            exp: exp.timestamp(),
            iat: now.timestamp(),
            role: who.role.to_owned(),
            sid: who.sid.to_owned(),
            email: who.email.to_owned(),
        };
        let token = jsonwebtoken::encode(&Header::new(Algorithm::EdDSA), &claims, &self.encoding)?;
        Ok((token, exp))
    }
}

/// A fresh refresh token: 32 bytes from the OS CSPRNG, URL-safe base64.
///
/// # Errors
/// [`AuthError::Crypto`] if the OS random source fails.
pub fn new_refresh_token() -> Result<String, AuthError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| AuthError::Crypto(format!("random source: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// SHA-256 of a refresh token, base64-encoded; this is what the database stores.
#[must_use]
pub fn hash_refresh_token(token: &str) -> String {
    sha256_b64(token)
}

/// SHA-256 of `text`, base64-encoded.
#[must_use]
pub fn sha256_b64(text: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(text.as_bytes()))
}
