//! Search text and page window of the admin lists: parsed once at each service boundary.
//!
//! The gateway and every service call the same parsers, so the limits live only here.
//! Statuses are built by the callers (gRPC `InvalidArgument`, HTTP 400).

use std::fmt;

use crate::sql::like_contains;

/// Largest page; also the default in the gateway.
pub const MAX_PAGE: i64 = 10;
/// Longest search text, in bytes (an email, RFC 5321).
const MAX_QUERY_BYTES: usize = 254;
/// Shortest non-empty search text, in characters.
const MIN_QUERY_CHARS: usize = 3;

/// A rejected page or search; [`field`](Self::field) names the request field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagingError {
    /// `limit` outside `1..=MAX_PAGE`.
    Limit,
    /// Negative `offset`.
    Offset,
    /// Search text over the byte limit.
    QueryTooLong,
    /// Non-empty search text under the character minimum.
    QueryTooShort,
}

impl PagingError {
    /// The request field the error is about.
    #[must_use]
    pub fn field(self) -> &'static str {
        match self {
            Self::Limit => "limit",
            Self::Offset => "offset",
            Self::QueryTooLong | Self::QueryTooShort => "query",
        }
    }
}

impl fmt::Display for PagingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limit => write!(f, "limit must be between 1 and {MAX_PAGE}"),
            Self::Offset => write!(f, "offset must not be negative"),
            Self::QueryTooLong => write!(f, "query must be at most {MAX_QUERY_BYTES} bytes"),
            Self::QueryTooShort => {
                write!(f, "query must have at least {MIN_QUERY_CHARS} characters")
            }
        }
    }
}

impl std::error::Error for PagingError {}

/// A non-empty, trimmed search text of valid length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search(String);

impl Search {
    /// Trims `raw`; blank means no search (`None`), otherwise the length is checked.
    ///
    /// # Errors
    /// [`PagingError::QueryTooLong`] over 254 bytes, [`PagingError::QueryTooShort`]
    /// under 3 characters.
    pub fn parse(raw: &str) -> Result<Option<Self>, PagingError> {
        let q = raw.trim();
        if q.len() > MAX_QUERY_BYTES {
            return Err(PagingError::QueryTooLong);
        }
        if q.is_empty() {
            return Ok(None);
        }
        if q.chars().count() < MIN_QUERY_CHARS {
            return Err(PagingError::QueryTooShort);
        }
        Ok(Some(Self(q.to_owned())))
    }

    /// The trimmed text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The `LIKE` pattern for an optional search; no search matches everything.
#[must_use]
pub fn like_pattern(search: Option<&Search>) -> String {
    like_contains(search.map_or("", Search::as_str))
}

/// A page window: `limit` in `1..=MAX_PAGE`, `offset >= 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    limit: i64,
    offset: i64,
}

impl Page {
    /// # Errors
    /// [`PagingError::Limit`] or [`PagingError::Offset`] for out-of-range values.
    pub fn parse(limit: i64, offset: i64) -> Result<Self, PagingError> {
        if !(1..=MAX_PAGE).contains(&limit) {
            return Err(PagingError::Limit);
        }
        if offset < 0 {
            return Err(PagingError::Offset);
        }
        Ok(Self { limit, offset })
    }

    #[must_use]
    pub fn limit(self) -> i64 {
        self.limit
    }

    #[must_use]
    pub fn offset(self) -> i64 {
        self.offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(raw: &str) -> Result<Option<String>, PagingError> {
        Search::parse(raw).map(|s| s.map(|s| s.as_str().to_owned()))
    }

    #[test]
    fn search_length_bounds_are_characters_at_the_bottom() {
        assert_eq!(search("ab"), Err(PagingError::QueryTooShort));
        assert_eq!(search("abc"), Ok(Some("abc".to_owned())));
        assert_eq!(search("яя"), Err(PagingError::QueryTooShort));
        assert_eq!(search("яяя"), Ok(Some("яяя".to_owned())));
    }

    #[test]
    fn search_length_bound_is_bytes_at_the_top() {
        assert!(search(&"a".repeat(254)).is_ok());
        assert_eq!(search(&"a".repeat(255)), Err(PagingError::QueryTooLong));
        // 127 two-byte characters are exactly 254 bytes; one more is 256.
        assert!(search(&"я".repeat(127)).is_ok());
        assert_eq!(search(&"я".repeat(128)), Err(PagingError::QueryTooLong));
    }

    #[test]
    fn search_is_trimmed_and_blank_means_none() {
        assert_eq!(search(""), Ok(None));
        assert_eq!(search("  \t "), Ok(None));
        assert_eq!(search("  abc "), Ok(Some("abc".to_owned())));
        assert_eq!(search(" ab "), Err(PagingError::QueryTooShort));
        let padded = format!("  {}  ", "a".repeat(254));
        assert!(search(&padded).is_ok());
    }

    #[test]
    fn like_pattern_escapes_and_defaults_to_everything() {
        assert_eq!(like_pattern(None), "%%");
        let s = Search::parse("a%c").unwrap();
        assert_eq!(like_pattern(s.as_ref()), r"%a\%c%");
    }

    #[test]
    fn page_limit_bounds() {
        for limit in [0, 11, -1] {
            assert_eq!(Page::parse(limit, 0), Err(PagingError::Limit));
        }
        for limit in [1, 10] {
            assert_eq!(Page::parse(limit, 0).unwrap().limit(), limit);
        }
    }

    #[test]
    fn page_offset_bounds() {
        assert_eq!(Page::parse(10, -1), Err(PagingError::Offset));
        assert_eq!(Page::parse(10, 0).unwrap().offset(), 0);
        assert_eq!(Page::parse(10, 50).unwrap().offset(), 50);
    }

    #[test]
    fn errors_name_their_field_and_message() {
        assert_eq!(PagingError::Limit.field(), "limit");
        assert_eq!(PagingError::Offset.field(), "offset");
        assert_eq!(PagingError::QueryTooLong.field(), "query");
        assert_eq!(PagingError::QueryTooShort.field(), "query");
        assert_eq!(
            PagingError::Limit.to_string(),
            "limit must be between 1 and 10"
        );
        assert_eq!(
            PagingError::QueryTooLong.to_string(),
            "query must be at most 254 bytes"
        );
        assert_eq!(
            PagingError::QueryTooShort.to_string(),
            "query must have at least 3 characters"
        );
    }
}
