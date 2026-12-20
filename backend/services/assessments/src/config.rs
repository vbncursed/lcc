//! Startup configuration, read from the environment.

use std::net::SocketAddr;

use common::config::{self, ConfigError, Lookup};

#[derive(Debug, PartialEq, Eq)]
pub struct Config {
    pub database_url: String,
    pub calc_url: String,
    pub catalog_url: String,
    pub grpc_addr: SocketAddr,
    pub health_addr: SocketAddr,
}

impl Config {
    /// # Errors
    /// [`ConfigError`] for a missing URL or a malformed address.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::load(&config::process_env)
    }

    /// # Errors
    /// As [`Config::from_env`], reading the variables through `get`.
    pub fn load(get: Lookup<'_>) -> Result<Self, ConfigError> {
        Ok(Self {
            database_url: config::required(get, "DATABASE_URL")?,
            calc_url: config::required(get, "CALC_URL")?,
            catalog_url: config::required(get, "CATALOG_URL")?,
            grpc_addr: config::socket_addr(get, "GRPC_ADDR", "0.0.0.0:50054")?,
            health_addr: config::socket_addr(get, "HEALTH_ADDR", "0.0.0.0:8084")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const REQUIRED: [(&str, &str); 3] = [
        ("DATABASE_URL", "postgres://x"),
        ("CALC_URL", "http://calc:50053"),
        ("CATALOG_URL", "http://catalog:50052"),
    ];

    fn load(pairs: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let m: HashMap<_, _> = pairs.iter().copied().collect();
        Config::load(&|k| m.get(k).map(|v| (*v).to_owned()))
    }

    #[test]
    fn defaults_apply_when_only_the_required_variables_are_given() {
        let c = load(&REQUIRED).expect("must load");
        assert_eq!(c.database_url, "postgres://x");
        assert_eq!(c.calc_url, "http://calc:50053");
        assert_eq!(c.catalog_url, "http://catalog:50052");
        assert_eq!(c.grpc_addr.to_string(), "0.0.0.0:50054");
        assert_eq!(c.health_addr.to_string(), "0.0.0.0:8084");
    }

    #[test]
    fn each_required_variable_is_named_when_missing() {
        for name in ["DATABASE_URL", "CALC_URL", "CATALOG_URL"] {
            let rest: Vec<_> = REQUIRED
                .iter()
                .filter(|(k, _)| *k != name)
                .copied()
                .collect();
            assert!(
                load(&rest)
                    .expect_err("must fail")
                    .to_string()
                    .contains(name),
                "{name}"
            );
        }
    }

    #[test]
    fn addresses_can_be_overridden_and_must_parse() {
        let with = |extra: (&'static str, &'static str)| {
            let mut v = REQUIRED.to_vec();
            v.push(extra);
            load(&v)
        };
        let c = with(("GRPC_ADDR", "127.0.0.1:1")).expect("must load");
        assert_eq!(c.grpc_addr.port(), 1);
        let c = with(("HEALTH_ADDR", "127.0.0.1:2")).expect("must load");
        assert_eq!(c.health_addr.port(), 2);
        let e = with(("GRPC_ADDR", "x")).expect_err("must fail");
        assert_eq!(e.to_string(), "invalid GRPC_ADDR");
        let e = with(("HEALTH_ADDR", "x")).expect_err("must fail");
        assert_eq!(e.to_string(), "invalid HEALTH_ADDR");
    }
}
