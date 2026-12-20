//! Startup configuration, read from the environment.

use std::net::SocketAddr;

use common::config::{self, ConfigError, Lookup};

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub database_url: String,
    pub grpc_addr: SocketAddr,
    pub health_addr: SocketAddr,
}

impl Config {
    /// # Errors
    /// [`ConfigError`] for a missing `DATABASE_URL` or a malformed address.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::load(&config::process_env)
    }

    /// # Errors
    /// As [`Config::from_env`], reading the variables through `get`.
    pub fn load(get: Lookup<'_>) -> Result<Self, ConfigError> {
        Ok(Self {
            database_url: config::required(get, "DATABASE_URL")?,
            grpc_addr: config::socket_addr(get, "GRPC_ADDR", "0.0.0.0:50052")?,
            health_addr: config::socket_addr(get, "HEALTH_ADDR", "0.0.0.0:8082")?,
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
    fn defaults_apply_when_only_the_database_is_given() {
        let c = load(&[("DATABASE_URL", "postgres://x")]).expect("must load");
        assert_eq!(c.database_url, "postgres://x");
        assert_eq!(c.grpc_addr.to_string(), "0.0.0.0:50052");
        assert_eq!(c.health_addr.to_string(), "0.0.0.0:8082");
    }

    #[test]
    fn database_url_is_required() {
        let e = load(&[]).expect_err("must fail");
        assert!(e.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn addresses_can_be_overridden_and_must_parse() {
        let c = load(&[
            ("DATABASE_URL", "d"),
            ("GRPC_ADDR", "127.0.0.1:1"),
            ("HEALTH_ADDR", "127.0.0.1:2"),
        ])
        .expect("must load");
        assert_eq!((c.grpc_addr.port(), c.health_addr.port()), (1, 2));
        let e = load(&[("DATABASE_URL", "d"), ("GRPC_ADDR", "x")]).expect_err("must fail");
        assert_eq!(e.to_string(), "invalid GRPC_ADDR");
        let e = load(&[("DATABASE_URL", "d"), ("HEALTH_ADDR", "x")]).expect_err("must fail");
        assert_eq!(e.to_string(), "invalid HEALTH_ADDR");
    }
}
