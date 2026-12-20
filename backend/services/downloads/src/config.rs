//! Startup configuration, read from the environment.

use std::net::SocketAddr;

use common::config::{self, ConfigError, Lookup};

/// How long a stored file lives when `FILE_RETENTION_DAYS` is not set.
const DEFAULT_RETENTION_DAYS: u64 = 90;
/// Beyond this the expiry timestamp would overflow.
const MAX_RETENTION_DAYS: u64 = 36_500;

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub database_url: String,
    pub file_retention_days: i64,
    pub grpc_addr: SocketAddr,
    pub health_addr: SocketAddr,
}

impl Config {
    /// # Errors
    /// [`ConfigError`] for a missing URL, a malformed address or a bad retention.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::load(&config::process_env)
    }

    /// # Errors
    /// As [`Config::from_env`], reading the variables through `get`.
    pub fn load(get: Lookup<'_>) -> Result<Self, ConfigError> {
        let days = config::positive(get, "FILE_RETENTION_DAYS", DEFAULT_RETENTION_DAYS)?;
        Ok(Self {
            database_url: config::required(get, "DATABASE_URL")?,
            file_retention_days: i64::try_from(days.min(MAX_RETENTION_DAYS)).unwrap_or(i64::MAX),
            grpc_addr: config::socket_addr(get, "GRPC_ADDR", "0.0.0.0:50055")?,
            health_addr: config::socket_addr(get, "HEALTH_ADDR", "0.0.0.0:8085")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn load(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let m: HashMap<_, _> = pairs.iter().copied().collect();
        Config::load(&|k| m.get(k).map(|v| (*v).to_owned()))
    }

    #[test]
    fn defaults_apply_when_only_the_database_url_is_given() {
        let c = load(&[("DATABASE_URL", "postgres://x")]).expect("must load");
        assert_eq!(c.database_url, "postgres://x");
        assert_eq!(c.file_retention_days, 90);
        assert_eq!(c.grpc_addr.to_string(), "0.0.0.0:50055");
        assert_eq!(c.health_addr.to_string(), "0.0.0.0:8085");
    }

    #[test]
    fn the_database_url_is_named_when_missing() {
        let e = load(&[]).expect_err("must fail");
        assert!(e.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn retention_is_overridable_and_must_be_at_least_one_day() {
        let with = |days| load(&[("DATABASE_URL", "x"), ("FILE_RETENTION_DAYS", days)]);
        assert_eq!(with("7").expect("must load").file_retention_days, 7);
        assert!(with("0").is_err());
        assert!(with("abc").is_err());
    }

    #[test]
    fn addresses_can_be_overridden_and_must_parse() {
        let with = |extra: (&'static str, &'static str)| load(&[("DATABASE_URL", "x"), extra]);
        assert_eq!(
            with(("GRPC_ADDR", "127.0.0.1:1"))
                .expect("ok")
                .grpc_addr
                .port(),
            1
        );
        assert_eq!(
            with(("HEALTH_ADDR", "127.0.0.1:2"))
                .expect("ok")
                .health_addr
                .port(),
            2
        );
        let e = with(("GRPC_ADDR", "x")).expect_err("must fail");
        assert_eq!(e.to_string(), "invalid GRPC_ADDR");
    }
}
