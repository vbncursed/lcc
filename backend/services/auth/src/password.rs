//! Argon2id password hashing.

use argon2::{Argon2, PasswordHasher, PasswordVerifier};

use crate::error::AuthError;

/// Hashes a password with Argon2id (library defaults) and a random salt.
///
/// # Errors
/// Returns [`AuthError::Crypto`] if hashing fails.
pub fn hash(password: &str) -> Result<String, AuthError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| AuthError::Crypto(e.to_string()))
}

/// Checks a password against a stored PHC hash. A malformed hash counts as a
/// mismatch.
#[must_use]
pub fn verify(password: &str, stored: &str) -> bool {
    Argon2::default()
        .verify_password(password.as_bytes(), stored)
        .is_ok()
}
