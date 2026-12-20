//! Startup configuration, read from the environment.

use std::net::SocketAddr;

use common::config::{self, ConfigError, Lookup};

use crate::sessions::CookieCfg;

/// Session lifetime when `REFRESH_TTL_SECS` is not set (7 days, as in `auth`).
const DEFAULT_REFRESH_TTL_SECS: u64 = 604_800;

#[derive(Debug)]
pub struct Config {
    pub http_addr: SocketAddr,
    pub auth_url: String,
    pub catalog_url: String,
    pub calc_url: String,
    pub assessments_url: String,
    pub downloads_url: String,
    pub redis_url: String,
    pub cookie: CookieCfg,
}

impl Config {
    /// # Errors
    /// [`ConfigError`] for a missing URL, a malformed address or TTL.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::load(&config::process_env)
    }

    /// # Errors
    /// As [`Config::from_env`], reading the variables through `get`.
    pub fn load(get: Lookup<'_>) -> Result<Self, ConfigError> {
        Ok(Self {
            http_addr: config::socket_addr(get, "HTTP_ADDR", "0.0.0.0:8080")?,
            auth_url: config::required(get, "AUTH_URL")?,
            catalog_url: config::required(get, "CATALOG_URL")?,
            calc_url: config::required(get, "CALC_URL")?,
            assessments_url: config::required(get, "ASSESSMENTS_URL")?,
            downloads_url: config::required(get, "DOWNLOADS_URL")?,
            redis_url: config::required(get, "REDIS_URL")?,
            cookie: CookieCfg {
                max_age_secs: config::positive(get, "REFRESH_TTL_SECS", DEFAULT_REFRESH_TTL_SECS)?,
                secure: config::or(get, "COOKIE_SECURE", "true") != "false",
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const REQUIRED: [(&str, &str); 6] = [
        ("AUTH_URL", "http://auth:50051"),
        ("CATALOG_URL", "http://catalog:50052"),
        ("CALC_URL", "http://calc:50053"),
        ("ASSESSMENTS_URL", "http://assessments:50054"),
        ("DOWNLOADS_URL", "http://downloads:50055"),
        ("REDIS_URL", "redis://redis:6379"),
    ];

    fn load_with(extra: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let m: HashMap<_, _> = REQUIRED.iter().chain(extra).copied().collect();
        Config::load(&|k| m.get(k).map(|v| (*v).to_owned()))
    }

    #[test]
    fn defaults_apply_when_only_the_urls_are_given() {
        let c = load_with(&[]).expect("must load");
        assert_eq!(c.http_addr.to_string(), "0.0.0.0:8080");
        assert_eq!(c.auth_url, "http://auth:50051");
        assert_eq!(c.assessments_url, "http://assessments:50054");
        assert_eq!(c.downloads_url, "http://downloads:50055");
        assert_eq!(c.redis_url, "redis://redis:6379");
        assert_eq!(c.cookie.max_age_secs, 604_800);
        assert!(c.cookie.secure);
    }

    #[test]
    fn each_required_variable_is_named_when_missing() {
        for name in REQUIRED.map(|(k, _)| k) {
            let m: HashMap<_, _> = REQUIRED
                .iter()
                .filter(|(k, _)| *k != name)
                .copied()
                .collect();
            let e = Config::load(&|k| m.get(k).map(|v| (*v).to_owned())).expect_err("must fail");
            assert!(e.to_string().contains(name), "{name}");
        }
    }

    #[test]
    fn overrides_and_bad_values() {
        let c = load_with(&[
            ("HTTP_ADDR", "127.0.0.1:9"),
            ("REFRESH_TTL_SECS", "60"),
            ("COOKIE_SECURE", "false"),
        ])
        .expect("must load");
        assert_eq!(c.http_addr.port(), 9);
        assert_eq!(c.cookie.max_age_secs, 60);
        assert!(!c.cookie.secure);
        // only the exact word `false` turns Secure off
        assert!(
            load_with(&[("COOKIE_SECURE", "0")])
                .expect("must load")
                .cookie
                .secure
        );
        let e = load_with(&[("HTTP_ADDR", "x")]).expect_err("must fail");
        assert_eq!(e.to_string(), "invalid HTTP_ADDR");
        let e = load_with(&[("REFRESH_TTL_SECS", "0")]).expect_err("must fail");
        assert!(e.to_string().contains("REFRESH_TTL_SECS"));
    }
}
