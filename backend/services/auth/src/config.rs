//! Startup configuration, read from the environment.

use std::net::SocketAddr;

use anyhow::Context;
use common::config::{self, Lookup};

use crate::{
    hash_gate,
    throttle::{self, Limits},
    tokens::{self, TokenSigner},
};

/// Everything `main` needs to start; secrets are never printed (no `Debug`).
pub struct Config {
    pub signer: TokenSigner,
    pub refresh_ttl_secs: u64,
    pub database_url: String,
    pub redis_url: String,
    pub grpc_addr: SocketAddr,
    pub health_addr: SocketAddr,
    /// Max concurrent Argon2 hashes (~19 MiB each).
    pub hash_permits: usize,
    pub limits: Limits,
    /// First admin to create: both variables set and non-empty.
    pub admin: Option<(String, String)>,
}

impl Config {
    /// # Errors
    /// A missing or malformed variable, or a signing key that is not an
    /// Ed25519 PEM.
    pub fn from_env() -> anyhow::Result<Self> {
        Self::load(&config::process_env)
    }

    /// # Errors
    /// As [`Config::from_env`], reading the variables through `get`.
    pub fn load(get: Lookup<'_>) -> anyhow::Result<Self> {
        let (key_pem, access_ttl, refresh_ttl_secs) = secrets(get)?;
        Ok(Self {
            signer: signer(&key_pem, access_ttl)?,
            refresh_ttl_secs,
            database_url: config::required(get, "DATABASE_URL")?,
            redis_url: config::required(get, "REDIS_URL")?,
            grpc_addr: config::socket_addr(get, "GRPC_ADDR", "0.0.0.0:50051")?,
            health_addr: config::socket_addr(get, "HEALTH_ADDR", "0.0.0.0:8081")?,
            hash_permits: hash_permits(get)?,
            limits: limits(get)?,
            admin: admin(get),
        })
    }
}

/// The signing key text and the two lifetimes, read in the order the startup errors rely on.
fn secrets(get: Lookup<'_>) -> anyhow::Result<(String, u64, u64)> {
    // The key is mandatory: refuse to start rather than generate one.
    let key_pem = config::required(get, "AUTH_SIGNING_KEY_PEM")?;
    let access_ttl = config::positive(get, "ACCESS_TTL_SECS", tokens::ACCESS_TTL_SECS)?;
    let refresh_ttl = config::positive(get, "REFRESH_TTL_SECS", tokens::REFRESH_TTL_SECS)?;
    Ok((key_pem, access_ttl, refresh_ttl))
}

fn signer(key_pem: &str, access_ttl: u64) -> anyhow::Result<TokenSigner> {
    Ok(TokenSigner::from_pem(key_pem)
        .context("AUTH_SIGNING_KEY_PEM")?
        .with_access_ttl_secs(i64::try_from(access_ttl).context("ACCESS_TTL_SECS too large")?))
}

fn hash_permits(get: Lookup<'_>) -> anyhow::Result<usize> {
    match get("AUTH_HASH_CONCURRENCY") {
        Some(v) => v.parse().context("invalid AUTH_HASH_CONCURRENCY"),
        None => Ok(hash_gate::default_permits()),
    }
}

fn limits(get: Lookup<'_>) -> Result<Limits, config::ConfigError> {
    Ok(Limits {
        per_email: config::positive(
            get,
            "LOGIN_MAX_FAILURES_PER_EMAIL",
            throttle::MAX_FAILURES_PER_EMAIL,
        )?,
        per_ip: config::positive(
            get,
            "LOGIN_MAX_FAILURES_PER_IP",
            throttle::MAX_FAILURES_PER_IP,
        )?,
        window_secs: config::positive(get, "LOGIN_THROTTLE_WINDOW_SECS", throttle::WINDOW_SECS)?,
    })
}

fn admin(get: Lookup<'_>) -> Option<(String, String)> {
    let (email, password) = (get("ADMIN_EMAIL")?, get("ADMIN_PASSWORD")?);
    (!email.is_empty() && !password.is_empty()).then_some((email, password))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ed25519_dalek::{
        SigningKey,
        pkcs8::{EncodePrivateKey, spki::der::pem::LineEnding},
    };

    use super::*;

    fn pem() -> String {
        SigningKey::from_bytes(&[7; 32])
            .to_pkcs8_pem(LineEnding::LF)
            .expect("must load")
            .to_string()
    }

    fn load(extra: &[(&str, &str)]) -> anyhow::Result<Config> {
        let key = pem();
        let mut m: HashMap<&str, &str> = HashMap::from([
            ("AUTH_SIGNING_KEY_PEM", key.as_str()),
            ("DATABASE_URL", "postgres://x"),
            ("REDIS_URL", "redis://r"),
        ]);
        m.extend(extra.iter().copied());
        Config::load(&|k| m.get(k).map(|v| (*v).to_owned()))
    }

    #[test]
    fn a_bad_refresh_lifetime_is_reported_before_a_bad_key() {
        let m = message(load(&[
            ("AUTH_SIGNING_KEY_PEM", "not a pem"),
            ("REFRESH_TTL_SECS", "0"),
        ]));
        assert!(m.contains("REFRESH_TTL_SECS"), "{m}");
    }

    fn message(r: anyhow::Result<Config>) -> String {
        format!("{:#}", r.err().expect("expected an error"))
    }

    #[test]
    fn defaults_apply_when_only_the_required_variables_are_given() {
        let c = load(&[]).expect("must load");
        assert_eq!(c.refresh_ttl_secs, tokens::REFRESH_TTL_SECS);
        assert_eq!(c.database_url, "postgres://x");
        assert_eq!(c.redis_url, "redis://r");
        assert_eq!(c.grpc_addr.to_string(), "0.0.0.0:50051");
        assert_eq!(c.health_addr.to_string(), "0.0.0.0:8081");
        assert_eq!(c.hash_permits, hash_gate::default_permits());
        let d = Limits::default();
        assert_eq!(
            (c.limits.per_email, c.limits.per_ip, c.limits.window_secs),
            (d.per_email, d.per_ip, d.window_secs)
        );
        assert!(c.admin.is_none());
    }

    #[test]
    fn required_variables_are_named_when_missing() {
        for name in ["AUTH_SIGNING_KEY_PEM", "DATABASE_URL", "REDIS_URL"] {
            let key = pem();
            let mut m = HashMap::from([
                ("AUTH_SIGNING_KEY_PEM", key.as_str()),
                ("DATABASE_URL", "d"),
                ("REDIS_URL", "r"),
            ]);
            m.remove(name);
            let r = Config::load(&|k| m.get(k).map(|v| (*v).to_owned()));
            assert!(message(r).contains(name), "{name}");
        }
    }

    #[test]
    fn a_key_that_is_not_ed25519_is_rejected_by_name() {
        let m = HashMap::from([("AUTH_SIGNING_KEY_PEM", "junk")]);
        let r = Config::load(&|k| m.get(k).map(|v| (*v).to_owned()));
        assert!(message(r).contains("AUTH_SIGNING_KEY_PEM"));
    }

    #[test]
    fn overrides_are_read() {
        let c = load(&[
            ("REFRESH_TTL_SECS", "60"),
            ("GRPC_ADDR", "127.0.0.1:1"),
            ("HEALTH_ADDR", "127.0.0.1:2"),
            ("AUTH_HASH_CONCURRENCY", "3"),
            ("LOGIN_MAX_FAILURES_PER_EMAIL", "4"),
            ("LOGIN_MAX_FAILURES_PER_IP", "5"),
            ("LOGIN_THROTTLE_WINDOW_SECS", "6"),
            ("ADMIN_EMAIL", "a@b.c"),
            ("ADMIN_PASSWORD", "pw"),
        ])
        .expect("must load");
        assert_eq!(c.refresh_ttl_secs, 60);
        assert_eq!((c.grpc_addr.port(), c.health_addr.port()), (1, 2));
        assert_eq!(c.hash_permits, 3);
        assert_eq!(
            (c.limits.per_email, c.limits.per_ip, c.limits.window_secs),
            (4, 5, 6)
        );
        assert_eq!(c.admin, Some(("a@b.c".to_owned(), "pw".to_owned())));
    }

    #[test]
    fn bad_values_are_rejected_by_name() {
        for (name, bad) in [
            ("ACCESS_TTL_SECS", "0"),
            ("ACCESS_TTL_SECS", "99999999999999999999"),
            ("REFRESH_TTL_SECS", "-1"),
            ("GRPC_ADDR", "x"),
            ("HEALTH_ADDR", "x"),
            ("AUTH_HASH_CONCURRENCY", "many"),
            ("LOGIN_MAX_FAILURES_PER_EMAIL", "0"),
            ("LOGIN_MAX_FAILURES_PER_IP", "0"),
            ("LOGIN_THROTTLE_WINDOW_SECS", "0"),
        ] {
            let m = message(load(&[(name, bad)]));
            assert!(m.contains(name), "{name}={bad}: {m}");
        }
        // an access TTL beyond i64 range is its own error
        let m = message(load(&[("ACCESS_TTL_SECS", "18446744073709551615")]));
        assert!(m.contains("too large"), "{m}");
    }

    #[test]
    fn admin_needs_both_variables_non_empty() {
        for pairs in [
            vec![("ADMIN_EMAIL", "a@b.c")],
            vec![("ADMIN_PASSWORD", "pw")],
            vec![("ADMIN_EMAIL", ""), ("ADMIN_PASSWORD", "pw")],
            vec![("ADMIN_EMAIL", "a@b.c"), ("ADMIN_PASSWORD", "")],
        ] {
            assert!(
                load(&pairs).expect("must load").admin.is_none(),
                "{pairs:?}"
            );
        }
    }
}
