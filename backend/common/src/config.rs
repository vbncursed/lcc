//! Environment-only configuration helpers.
//!
//! Services read `GRPC_ADDR`, `HEALTH_ADDR` and `DATABASE_URL` through these.

use std::net::SocketAddr;

use thiserror::Error;

/// Configuration error.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// A required environment variable is absent or not valid unicode.
    #[error("missing required environment variable {0}")]
    Missing(String),
    /// A variable is not a positive integer.
    #[error("{0} must be a positive integer")]
    Invalid(String),
    /// A variable is not a socket address.
    #[error("invalid {0}")]
    BadAddress(String),
}

/// Where variables come from: the process environment in a service, a map in a test.
pub type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The process environment as a [`Lookup`]. Unset is `None`; so is a value
/// that is not valid UTF-8, with a warning (logging may not be set up yet at
/// config time, so the line can be lost).
#[must_use]
pub fn process_env(name: &str) -> Option<String> {
    from_var(name, std::env::var(name))
}

fn from_var(name: &str, var: Result<String, std::env::VarError>) -> Option<String> {
    match var {
        Ok(v) => Some(v),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            tracing::warn!(variable = name, "ignoring a value that is not valid UTF-8");
            None
        }
    }
}

/// Reads a required variable from `get`.
///
/// # Errors
/// Returns [`ConfigError::Missing`] naming the variable if it is absent.
pub fn required(get: Lookup<'_>, name: &str) -> Result<String, ConfigError> {
    get(name).ok_or_else(|| ConfigError::Missing(name.to_owned()))
}

/// Reads a variable from `get`, falling back to `default` when absent.
#[must_use]
pub fn or(get: Lookup<'_>, name: &str, default: &str) -> String {
    get(name).unwrap_or_else(|| default.to_owned())
}

/// Reads a positive integer variable from `get`, `default` when absent.
///
/// # Errors
/// [`ConfigError::Invalid`] if it is unparsable, zero or negative.
pub fn positive(get: Lookup<'_>, name: &str, default: u64) -> Result<u64, ConfigError> {
    parse_positive(name, get(name).as_deref(), default)
}

/// Reads a socket address variable from `get`, `default` when absent.
///
/// # Errors
/// [`ConfigError::BadAddress`] if the value is not a socket address.
pub fn socket_addr(get: Lookup<'_>, name: &str, default: &str) -> Result<SocketAddr, ConfigError> {
    or(get, name, default)
        .parse()
        .map_err(|_| ConfigError::BadAddress(name.to_owned()))
}

/// Reads a required environment variable.
///
/// # Errors
/// Returns [`ConfigError::Missing`] naming the variable if it is unset or invalid.
pub fn env_required(name: &str) -> Result<String, ConfigError> {
    required(&process_env, name)
}

/// Reads an environment variable, falling back to `default` when unset.
#[must_use]
pub fn env_or(name: &str, default: &str) -> String {
    or(&process_env, name, default)
}

/// Reads a positive integer variable (e.g. a TTL in seconds), `default` when unset.
///
/// # Errors
/// [`ConfigError::Invalid`] if it is unparsable, zero or negative.
pub fn env_positive(name: &str, default: u64) -> Result<u64, ConfigError> {
    positive(&process_env, name, default)
}

fn parse_positive(name: &str, raw: Option<&str>, default: u64) -> Result<u64, ConfigError> {
    match raw {
        None => Ok(default),
        Some(v) => match v.trim().parse::<u64>() {
            Ok(n) if n > 0 => Ok(n),
            _ => Err(ConfigError::Invalid(name.to_owned())),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_utf8_value_is_treated_as_unset() {
        use std::env::VarError;
        let bad = VarError::NotUnicode(std::ffi::OsString::from("x"));
        assert_eq!(from_var("T", Err(bad)), None);
        assert_eq!(from_var("T", Err(VarError::NotPresent)), None);
        assert_eq!(from_var("T", Ok("v".into())), Some("v".into()));
    }

    #[test]
    fn positive_parsing_rejects_zero_negative_and_junk() {
        assert_eq!(parse_positive("T", None, 7).unwrap(), 7);
        assert_eq!(parse_positive("T", Some("60"), 7).unwrap(), 60);
        for bad in ["0", "-5", "abc", "", "1.5"] {
            let err = parse_positive("T_TTL", Some(bad), 7).unwrap_err();
            assert!(err.to_string().contains("T_TTL"), "{bad}");
        }
    }

    fn from<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn lookups_read_required_default_and_positive_values() {
        let get = from(&[("A", "x"), ("N", " 5 "), ("Z", "0")]);
        assert_eq!(required(&get, "A").unwrap(), "x");
        assert!(required(&get, "B").unwrap_err().to_string().contains('B'));
        assert_eq!(or(&get, "A", "d"), "x");
        assert_eq!(or(&get, "B", "d"), "d");
        assert_eq!(positive(&get, "N", 9).unwrap(), 5);
        assert_eq!(positive(&get, "B", 9).unwrap(), 9);
        assert!(positive(&get, "Z", 9).is_err());
    }

    #[test]
    fn socket_addr_defaults_and_rejects_junk() {
        let get = from(&[("OK", "127.0.0.1:1"), ("BAD", "nope")]);
        assert_eq!(socket_addr(&get, "OK", "0.0.0.0:2").unwrap().port(), 1);
        assert_eq!(socket_addr(&get, "NONE", "0.0.0.0:2").unwrap().port(), 2);
        let e = socket_addr(&get, "BAD", "0.0.0.0:2").unwrap_err();
        assert_eq!(e.to_string(), "invalid BAD");
    }

    #[test]
    fn env_required_reports_missing_name() {
        let err = env_required("LCC_TEST_SURELY_UNSET_VAR").unwrap_err();
        assert!(err.to_string().contains("LCC_TEST_SURELY_UNSET_VAR"));
    }

    #[test]
    fn env_or_returns_default_when_unset() {
        assert_eq!(
            env_or("LCC_TEST_SURELY_UNSET_VAR_2", "fallback"),
            "fallback"
        );
    }
}
